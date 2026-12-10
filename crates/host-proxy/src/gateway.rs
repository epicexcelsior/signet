//! Shared authorization boundary and fixed-policy Unix socket service.
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use crate::{
    audit::AuditLog,
    crypto::verify_receipt,
    transport::{now_ms, SignetTransport},
};
use rand::RngCore;
use serde::{Deserialize, Serialize};
use signet_proto::{
    keccak256, ActionKind, ChallengeRequest, Decision, RiskTier, SignedReceipt, PROTOCOL_VERSION,
};

pub fn challenge(
    domain: &str,
    canonical: &[u8],
    tier: RiskTier,
    lines: Vec<String>,
) -> ChallengeRequest {
    let mut nonce = [0; 32];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ts_ms = now_ms();
    ChallengeRequest {
        v: PROTOCOL_VERSION,
        challenge_id: format!("{domain}-{}", hex::encode(nonce)),
        nonce,
        ts_ms,
        expires_ms: ts_ms + 120_000,
        ttl_ms: 120_000,
        kind: ActionKind::ToolCall,
        host_claimed_tier: tier,
        summary_lines: display_lines(lines),
        action_hash: keccak256(canonical),
        confirm_code: None,
        eip3009: None,
    }
}

fn display_lines(lines: Vec<String>) -> Vec<String> {
    lines
        .into_iter()
        .flat_map(|line| {
            let safe: String = line
                .chars()
                .map(|ch| {
                    if ch.is_control() {
                        ch.escape_debug().to_string()
                    } else {
                        ch.to_string()
                    }
                })
                .collect();
            safe.chars()
                .collect::<Vec<_>>()
                .chunks(32)
                .map(|chunk| chunk.iter().collect())
                .collect::<Vec<String>>()
        })
        .collect()
}

/// Reject all failures, including unsigned KILL_SWITCH. Record them before returning.
pub fn authorize_receipt(
    req: &ChallengeRequest,
    receipt: &SignedReceipt,
    pin: Option<&[u8]>,
    audit: &AuditLog,
) -> Result<(), String> {
    let result = (|| {
        let pin = pin.ok_or("gateway requires a trusted signer public key pin")?;
        verify_receipt(receipt, Some(pin))?;
        if receipt.challenge_id != req.challenge_id {
            return Err("receipt challenge ID mismatch".into());
        }
        if receipt.signed_digest != req.action_hash {
            return Err("receipt action digest mismatch".into());
        }
        if receipt.effective_tier < req.host_claimed_tier {
            return Err("receipt risk tier downgraded".into());
        }
        if receipt.decision != Decision::Allow {
            return Err(format!("decision {}", receipt.decision.as_str()));
        }
        let now = now_ms();
        if now < req.ts_ms
            || now >= req.expires_ms
            || req.expires_ms.saturating_sub(req.ts_ms) > req.ttl_ms
        {
            return Err("challenge expired or invalid lifetime".into());
        }
        Ok(())
    })();
    let verified = verify_receipt(receipt, pin).is_ok();
    if verified {
        audit.append(req, receipt)?;
    }
    audit.append_gateway_event(
        req,
        receipt.decision.as_str(),
        verified,
        result.as_ref().err().map_or("approved", String::as_str),
    )?;
    result
}

pub fn request_receipt(
    req: &ChallengeRequest,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<SignedReceipt, String> {
    match transport.request_approval(req) {
        Ok(receipt) => Ok(receipt),
        Err(error) => {
            audit.append_gateway_event(req, "TRANSPORT_ERROR", false, &error)?;
            Err(error)
        }
    }
}

pub const MAX_GATEWAY_LINE_BYTES: usize = 64 * 1024;
/// Bounded NDJSON reader, including when a peer never sends a newline.
pub fn read_line(reader: &mut impl BufRead, max: usize) -> Result<Option<String>, String> {
    let mut out = Vec::new();
    loop {
        let bytes = reader.fill_buf().map_err(|e| e.to_string())?;
        if bytes.is_empty() {
            return if out.is_empty() {
                Ok(None)
            } else {
                Err("unterminated JSON line".into())
            };
        }
        let count = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        if out.len() + count > max {
            return Err("JSON line exceeds size limit".into());
        }
        out.extend_from_slice(&bytes[..count]);
        reader.consume(count);
        if out.last() == Some(&b'\n') {
            return String::from_utf8(out).map(Some).map_err(|e| e.to_string());
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case", deny_unknown_fields)]
pub enum GatewayCall {
    GitPush {
        branch: String,
        force: bool,
    },
    SolanaTransfer {
        asset: String,
        amount: String,
        to: String,
        cluster: String,
        blockhash: Option<String>,
    },
}

/// Paths and remote are server-owned; the sandbox can supply intent fields only.
pub struct GatewayConfig {
    pub playground: PathBuf,
    pub socket: PathBuf,
}

pub struct GatewayHandle {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
    socket: PathBuf,
}
impl Drop for GatewayHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let _ = std::fs::remove_file(&self.socket);
    }
}

pub fn spawn_gateway(
    config: GatewayConfig,
    mut transport: Box<dyn SignetTransport + Send>,
) -> Result<GatewayHandle, String> {
    use std::os::unix::fs::PermissionsExt;
    let lock = crate::playground::lock_playground(&config.playground)?;
    let audit = AuditLog::open(config.playground.join("audit.db"))?;
    let listener = UnixListener::bind(&config.socket).map_err(|e| format!("gateway bind: {e}"))?;
    std::fs::set_permissions(&config.socket, std::fs::Permissions::from_mode(0o600))
        .map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let socket = config.socket.clone();
    let stop = Arc::new(AtomicBool::new(false));
    let stopping = stop.clone();
    let join = thread::spawn(move || {
        let _lock = lock;
        while !stopping.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    let result = (|| {
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .map_err(|e| e.to_string())?;
                        stream
                            .set_write_timeout(Some(Duration::from_secs(2)))
                            .map_err(|e| e.to_string())?;
                        let line = read_line(&mut BufReader::new(&stream), MAX_GATEWAY_LINE_BYTES)?
                            .ok_or("empty gateway request")?;
                        let call = serde_json::from_str(&line)
                            .map_err(|e| format!("invalid gateway request: {e}"))?;
                        dispatch(call, &config.playground, transport.as_mut(), &audit)
                    })();
                    let response = match result {
                        Ok(value) => serde_json::json!({"ok":true,"result":value}),
                        Err(error) => serde_json::json!({"ok":false,"error":error}),
                    };
                    let _ = writeln!(stream, "{response}");
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(_) => break,
            }
        }
    });
    Ok(GatewayHandle {
        stop,
        join: Some(join),
        socket,
    })
}

fn dispatch(
    call: GatewayCall,
    dir: &Path,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<serde_json::Value, String> {
    match call {
        GatewayCall::GitPush { branch, force } => {
            let action = crate::git_gate::GitPush::prepare(
                &dir.join("work"),
                dir.join("remote.git").to_str().ok_or("non UTF-8 remote")?,
                &branch,
                force,
            )?;
            crate::git_gate::request_and_execute_git_push(&action, transport, audit)
                .map(|sha| serde_json::json!({"head":sha}))
        }
        GatewayCall::SolanaTransfer {
            asset,
            amount,
            to,
            cluster,
            blockhash,
        } => {
            let sender = crate::solana_gate::read_sender(&dir.join("secrets/solana-devnet.pub"))?;
            let action = crate::solana_gate::SolanaTransfer::new(
                &asset,
                &amount,
                &to,
                &cluster,
                sender,
                blockhash.as_deref(),
            )?;
            let result = crate::solana_gate::request_and_execute_solana_transfer(
                &action,
                &dir.join("secrets/solana-devnet.json"),
                transport,
                audit,
            )?;
            serde_json::to_value(result).map_err(|e| e.to_string())
        }
    }
}

pub fn gateway_call(socket: &Path, call: &GatewayCall) -> Result<serde_json::Value, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("gateway connect: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(130)))
        .map_err(|e| e.to_string())?;
    writeln!(
        stream,
        "{}",
        serde_json::to_string(call).map_err(|e| e.to_string())?
    )
    .map_err(|e| e.to_string())?;
    let line = read_line(&mut BufReader::new(stream), MAX_GATEWAY_LINE_BYTES)?
        .ok_or("gateway closed without response")?;
    let response: serde_json::Value = serde_json::from_str(&line).map_err(|e| e.to_string())?;
    if response["ok"] != true {
        return Err(response["error"]
            .as_str()
            .unwrap_or("gateway blocked")
            .to_string());
    }
    Ok(response["result"].clone())
}
