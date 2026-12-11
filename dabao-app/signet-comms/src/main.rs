//! MMU-isolated USB-CDC NDJSON framing and parsing. This process has no keystore
//! dependency. It sends validated frames to the vault over a bounded Xous IPC lend.

use num_traits::ToPrimitive;
use signet_ipc::{
    unpack_ui_tick, UiTelemetry, VaultIpcExchange, VaultOpcode, MAX_IPC_PAYLOAD,
    SERVER_NAME_SIGNET_UI_TELEMETRY, SERVER_NAME_SIGNET_VAULT, TELEMETRY_OPCODE_UI_TICK,
};
use signet_proto::{
    bit_sprites::BitAnimState, UiTick, WireFrame, HEARTBEAT_TIMEOUT_MS, MAX_FRAME_BYTES,
    OWC_QUANTUM_MICRO_USDC, PROTOCOL_VERSION,
};
use std::sync::{Arc, Mutex};
use usb_bao1x::{UsbDeviceState, UsbHid};
use xous_ipc::Buffer;

mod ndjson_tx;

struct UsbTx<'a> {
    usb: &'a UsbHid,
    tt: &'a ticktimer::Ticktimer,
}

impl ndjson_tx::SerialTx for UsbTx<'_> {
    fn configured(&self) -> bool {
        self.usb.status() == UsbDeviceState::Configured
    }
    fn send(&self, bytes: &[u8]) -> Result<usize, ()> {
        self.usb.serial_send(bytes).map_err(|_| ())
    }
    fn elapsed_ms(&self) -> u64 {
        self.tt.elapsed_ms()
    }
    fn sleep_ms(&self, ms: usize) -> Result<(), ()> {
        self.tt.sleep_ms(ms).map_err(|_| ())
    }
}

fn send_ndjson_line(
    usb: &UsbHid,
    tt: &ticktimer::Ticktimer,
    frame: &WireFrame,
    tx: &Mutex<()>,
    pending: &Mutex<Vec<u8>>,
    telemetry: bool,
) -> bool {
    let Ok(mut bytes) = serde_json::to_vec(frame) else {
        return false;
    };
    if bytes.len() >= MAX_FRAME_BYTES {
        return false;
    }
    bytes.push(b'\n');

    ndjson_tx::send_line(&UsbTx { usb, tt }, &bytes, tx, pending, telemetry)
}

fn telemetry_loop(sid: xous::SID, tx: Arc<Mutex<()>>, pending: Arc<Mutex<Vec<u8>>>) {
    let tt = ticktimer::Ticktimer::new().expect("telemetry ticktimer");
    let usb = UsbHid::new();
    loop {
        let Ok(msg) = xous::receive_message(sid) else {
            continue;
        };
        let Some(memory) = msg.body.memory_message() else {
            continue;
        };
        if memory.id != TELEMETRY_OPCODE_UI_TICK || memory.buf.len() > 4096 {
            continue;
        }
        let observation = {
            let buf = unsafe { Buffer::from_memory_message(memory) };
            buf.to_original::<UiTelemetry, _>()
        };
        // Return the immutable loan before USB can wait on backpressure. The
        // vault worker may then take the newest snapshot while this line sends.
        drop(msg);
        let Ok(observation) = observation else {
            continue;
        };
        let tick = unpack_ui_tick(observation.words.map(|word| word as usize));
        let Some(state) = BitAnimState::from_code(tick.state_code) else {
            continue;
        };
        if usb.status() != UsbDeviceState::Configured {
            continue;
        }
        let dial = tick
            .dialed_code
            .map(|b| if b == 0 { '_' } else { char::from(b) });
        let frame = WireFrame::UiTick(UiTick {
            v: PROTOCOL_VERSION,
            state: state.as_str().into(),
            scroll_idx: tick.scroll_idx,
            scroll_total: tick.scroll_total,
            armed: tick.armed,
            anim_frame: tick.anim_frame,
            dial_delta: (tick.dial_delta != 0).then_some(tick.dial_delta),
            dial_position: observation.has_buttons.then_some(observation.dial_position),
            wheel_char: (tick.wheel_char != 0).then(|| char::from(tick.wheel_char).to_string()),
            dialed_code: (tick.wheel_char != 0).then(|| dial.iter().collect()),
            tier: match tick.tier_code {
                0..=3 => Some(format!("T{}", tick.tier_code)),
                _ => None,
            },
            spent_micro_usdc: Some(u64::from(tick.spent_owc_ticks) * OWC_QUANTUM_MICRO_USDC),
            oled_frame: observation.has_frame.then(|| {
                use std::fmt::Write;
                let mut hex = String::with_capacity(observation.framebuffer.len() * 2);
                for byte in observation.framebuffer {
                    let _ = write!(hex, "{byte:02x}");
                }
                hex
            }),
            ok_pressed: observation.has_buttons.then_some(observation.ok_pressed),
            deny_pressed: observation.has_buttons.then_some(observation.deny_pressed),
        });
        // Drops before byte 0 on backpressure; once started, finishes the line.
        let _ = send_ndjson_line(&usb, &tt, &frame, &tx, &pending, true);
    }
}

fn forward_to_vault(
    vault_cid: xous::CID,
    opcode: VaultOpcode,
    payload: &[u8],
    heartbeat_deadline_ms: u64,
) -> Option<Vec<u8>> {
    if payload.len() > MAX_IPC_PAYLOAD {
        return None;
    }
    let mut ex = VaultIpcExchange {
        heartbeat_deadline_ms,
        req_len: payload.len() as u32,
        ..VaultIpcExchange::default()
    };
    ex.payload[..payload.len()].copy_from_slice(payload);

    let mut buf = Buffer::into_buf(ex).ok()?;
    buf.lend_mut(vault_cid, opcode.to_u32()?).ok()?;
    let ret = buf.to_original::<VaultIpcExchange, _>().ok()?;
    if !ret.ok {
        return None;
    }
    Some(ret.payload.get(..ret.resp_len as usize)?.to_vec())
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    log::info!("signet-comms started (PID={})", xous::process::id());

    let tt = ticktimer::Ticktimer::new().unwrap();
    let xns = xous_names::XousNames::new().unwrap();
    let telemetry_sid = xns
        .register_name(SERVER_NAME_SIGNET_UI_TELEMETRY, Some(1))
        .expect("signet-comms: telemetry registration failed");
    let tx = Arc::new(Mutex::new(()));
    let pending = Arc::new(Mutex::new(Vec::new()));
    let (telemetry_tx, telemetry_pending) = (Arc::clone(&tx), Arc::clone(&pending));
    std::thread::spawn(move || telemetry_loop(telemetry_sid, telemetry_tx, telemetry_pending));
    #[cfg(feature = "board-dabao")]
    {
        signet_oled::wait_for_hal();
        bao1x_hal_service::Hal::new().set_preemption(true);
    }
    let vault_cid = xns
        .request_connection_blocking(SERVER_NAME_SIGNET_VAULT)
        .expect("signet-comms: failed to connect to signet-vault");
    let usb = UsbHid::new();
    let mut line_buf = Vec::with_capacity(MAX_FRAME_BYTES);
    let mut discard_until_nl = false;
    let mut last_host_activity_ms: Option<u64> = None;

    loop {
        while usb.status() != UsbDeviceState::Configured {
            last_host_activity_ms = None;
            line_buf.clear();
            discard_until_nl = false;
            tt.sleep_ms(20).expect("signet-comms: USB wait failed");
        }

        // Buffer all 64-byte USB-CDC packets in usb-bao1x until '\n' arrives so
        // multi-packet NDJSON challenges cannot be stranded in serial_buf between calls.
        let chunk = usb.serial_wait_ascii(Some('\n'));
        if usb.status() != UsbDeviceState::Configured {
            last_host_activity_ms = None;
            line_buf.clear();
            discard_until_nl = false;
            continue;
        }
        for byte in chunk.into_bytes() {
            if byte != b'\n' {
                if !discard_until_nl {
                    if line_buf.len() == MAX_FRAME_BYTES {
                        line_buf.clear();
                        discard_until_nl = true;
                        log::warn!("signet-comms: dropped oversized frame");
                    } else {
                        line_buf.push(byte);
                    }
                }
                continue;
            }
            if std::mem::take(&mut discard_until_nl) || line_buf.iter().all(u8::is_ascii_whitespace)
            {
                line_buf.clear();
                continue;
            }

            let now_ms = tt.elapsed_ms();
            if last_host_activity_ms
                .is_some_and(|last_ms| now_ms.saturating_sub(last_ms) > HEARTBEAT_TIMEOUT_MS)
            {
                log::warn!("signet-comms: heartbeat expired");
                last_host_activity_ms = None;
            }

            // Forward original bytes so a MAX_FRAME_BYTES wire frame fits even when
            // normalized JSON would grow through added fields or hex prefixes.
            match serde_json::from_slice::<WireFrame>(&line_buf) {
                Ok(WireFrame::Ping(ping)) if ping.v == PROTOCOL_VERSION => {
                    let sent = forward_to_vault(vault_cid, VaultOpcode::Ping, &line_buf, 0)
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                        .is_some_and(|pong| {
                            send_ndjson_line(
                                &usb,
                                &tt,
                                &WireFrame::Pong(pong),
                                &tx,
                                &pending,
                                false,
                            )
                        });
                    last_host_activity_ms = sent.then_some(now_ms);
                }
                Ok(WireFrame::Challenge(_)) => {
                    if let Some(last_ms) = last_host_activity_ms {
                        let deadline_ms = last_ms.saturating_add(HEARTBEAT_TIMEOUT_MS);
                        let sent = forward_to_vault(
                            vault_cid,
                            VaultOpcode::EvaluateChallenge,
                            &line_buf,
                            deadline_ms,
                        )
                        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                        .is_some_and(|receipt| {
                            send_ndjson_line(
                                &usb,
                                &tt,
                                &WireFrame::Receipt(receipt),
                                &tx,
                                &pending,
                                false,
                            )
                        });
                        if !sent {
                            last_host_activity_ms = None;
                            log::warn!("signet-comms: challenge exchange failed");
                        }
                    } else {
                        log::warn!("signet-comms: challenge dropped without a recent heartbeat");
                    }
                }
                Ok(_) => log::warn!("signet-comms: unexpected host frame dropped"),
                Err(err) => log::warn!("signet-comms: malformed NDJSON frame dropped: {}", err),
            }
            line_buf.clear();
        }
    }
}
