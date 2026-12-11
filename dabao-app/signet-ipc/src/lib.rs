//! Bounded Xous IPC boundary between `signet-comms` (untrusted USB NDJSON parser)
//! and `signet-vault` (MMU-isolated signing & policy engine).

/// The vault reserves one name-server connection for `signet-comms`. Xous
/// grants that connection to the first caller.
pub const SERVER_NAME_SIGNET_VAULT: &str = "_Signet Vault Server_";

pub const SERVER_NAME_SIGNET_UI_TELEMETRY: &str = "_Signet UI Telemetry_";
pub const TELEMETRY_OPCODE_UI_TICK: usize = 1;

/// Fixed-width telemetry payload. No MMU loan or allocation is needed to send it.
/// State codes are `signet_proto::bit_sprites::BitAnimState` discriminants;
/// tier 0..=3 means T0..=T3, 255 means absent. Zero wheel/dial bytes mean absent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PackedUiTick {
    pub state_code: u8,
    pub scroll_idx: u16,
    pub scroll_total: u16,
    pub armed: bool,
    pub anim_frame: u8,
    pub dial_delta: i8,
    pub wheel_char: u8,
    pub tier_code: u8,
    pub spent_owc_ticks: u32,
    pub dialed_code: [u8; 2],
}

/// Four 32-bit words even on a 64-bit host, matching Xous RV32 scalars.
pub const fn pack_ui_tick(t: PackedUiTick) -> [usize; 4] {
    [
        (t.scroll_idx as u32 | ((t.scroll_total as u32) << 16)) as usize,
        (t.state_code as u32
            | ((t.anim_frame as u32) << 8)
            | ((t.dial_delta as u8 as u32) << 16)
            | ((t.wheel_char as u32) << 24)) as usize,
        (t.tier_code as u32
            | ((t.armed as u32) << 8)
            | ((t.dialed_code[0] as u32) << 16)
            | ((t.dialed_code[1] as u32) << 24)) as usize,
        t.spent_owc_ticks as usize,
    ]
}

pub const fn unpack_ui_tick(words: [usize; 4]) -> PackedUiTick {
    PackedUiTick {
        scroll_idx: words[0] as u16,
        scroll_total: (words[0] >> 16) as u16,
        state_code: words[1] as u8,
        anim_frame: (words[1] >> 8) as u8,
        dial_delta: (words[1] >> 16) as u8 as i8,
        wheel_char: (words[1] >> 24) as u8,
        tier_code: words[2] as u8,
        armed: words[2] & 0x100 != 0,
        dialed_code: [(words[2] >> 16) as u8, (words[2] >> 24) as u8],
        spent_owc_ticks: words[3] as u32,
    }
}

/// Maximum NDJSON payload size. The archive and its metadata fit in two MMU pages.
pub const MAX_IPC_PAYLOAD: usize = 4_096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, num_derive::FromPrimitive, num_derive::ToPrimitive)]
pub enum VaultOpcode {
    /// Health / heartbeat query returning armed status and hardware OWC spend total.
    Ping = 1,
    /// Evaluate `ChallengeRequest`, run physical Friction FSM, commit OWC, and sign receipt.
    EvaluateChallenge = 2,
}

#[derive(Debug, Clone, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
pub struct VaultIpcExchange {
    /// Xous uptime deadline from the last accepted ping, used for challenges.
    pub heartbeat_deadline_ms: u64,
    pub req_len: u32,
    pub resp_len: u32,
    pub ok: bool,
    /// Original NDJSON frame bytes in a request, serialized pong or receipt in a reply.
    pub payload: [u8; MAX_IPC_PAYLOAD],
}

impl Default for VaultIpcExchange {
    fn default() -> Self {
        Self {
            heartbeat_deadline_ms: 0,
            req_len: 0,
            resp_len: 0,
            ok: false,
            payload: [0u8; MAX_IPC_PAYLOAD],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn telemetry_preserves_all_rv32_bits() {
        for dial_delta in [i8::MIN, -1, 0, 1, i8::MAX] {
            for armed in [false, true] {
                let tick = PackedUiTick {
                    state_code: 255,
                    scroll_idx: 65535,
                    scroll_total: 65534,
                    armed,
                    anim_frame: 254,
                    dial_delta,
                    wheel_char: 253,
                    tier_code: 252,
                    spent_owc_ticks: u32::MAX,
                    dialed_code: [b'A', b'7'],
                };
                let words = pack_ui_tick(tick);
                assert!(words.iter().all(|&word| word <= u32::MAX as usize));
                assert_eq!(unpack_ui_tick(words), tick);
            }
        }
    }

    #[test]
    fn full_payload_fits_two_pages_and_round_trips() {
        let ex = VaultIpcExchange {
            req_len: MAX_IPC_PAYLOAD as u32,
            payload: [b'x'; MAX_IPC_PAYLOAD],
            ..VaultIpcExchange::default()
        };
        let archive = rkyv::to_bytes::<rkyv::rancor::Error>(&ex).unwrap();
        assert_eq!(archive.len().div_ceil(4_096), 2);

        let decoded = rkyv::from_bytes::<VaultIpcExchange, rkyv::rancor::Error>(&archive).unwrap();
        assert_eq!(decoded.req_len, 4_096);
        assert_eq!(decoded.payload, ex.payload);
    }
}
