//! Bounded Xous IPC boundary between `signet-comms` (untrusted USB NDJSON parser)
//! and `signet-vault` (MMU-isolated signing & policy engine).

/// The vault reserves one name-server connection for `signet-comms`. Xous
/// grants that connection to the first caller.
pub const SERVER_NAME_SIGNET_VAULT: &str = "_Signet Vault Server_";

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
