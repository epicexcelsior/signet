//! MMU-isolated USB-CDC NDJSON framing and parsing. This process has no keystore
//! dependency. It sends validated frames to the vault over a bounded Xous IPC lend.

use num_traits::ToPrimitive;
use signet_ipc::{VaultIpcExchange, VaultOpcode, MAX_IPC_PAYLOAD, SERVER_NAME_SIGNET_VAULT};
use signet_proto::{WireFrame, HEARTBEAT_TIMEOUT_MS, MAX_FRAME_BYTES, PROTOCOL_VERSION};
use usb_bao1x::{UsbDeviceState, UsbHid};
use xous_ipc::Buffer;

const MAX_TX_STALLS: usize = 64;

fn send_ndjson_line(usb: &UsbHid, tt: &ticktimer::Ticktimer, frame: &WireFrame) -> bool {
    let Ok(mut bytes) = serde_json::to_vec(frame) else {
        return false;
    };
    if bytes.len() > MAX_FRAME_BYTES {
        return false;
    }
    bytes.push(b'\n');

    let mut offset = 0;
    let mut stalls = 0;
    while offset < bytes.len() {
        match usb.serial_send(&bytes[offset..]) {
            Ok(0) if stalls < MAX_TX_STALLS && usb.status() == UsbDeviceState::Configured => {
                stalls += 1;
                if tt.sleep_ms(2).is_err() {
                    return false;
                }
            }
            Ok(0) | Err(_) => return false,
            Ok(n) => offset += n,
        }
    }
    true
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
    #[cfg(feature = "board-dabao")]
    {
        let _ = xns
            .request_connection_blocking(bao1x_api::SERVER_NAME_BAO1X_HAL)
            .expect("signet-comms: bao1x-hal-service unavailable");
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
                        .is_some_and(|pong| send_ndjson_line(&usb, &tt, &WireFrame::Pong(pong)));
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
                            send_ndjson_line(&usb, &tt, &WireFrame::Receipt(receipt))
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
