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
    gh_issue_gate, git_gate,
    live_env::{redact_secrets, LiveConfig},
    playground::PlaygroundLock,
    solana_gate,
    transport::{now_ms, SignetTransport},
    webhook_gate,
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
    challenge_with_review_lines(domain, canonical, tier, display_lines(lines))
}

pub(crate) fn challenge_with_review_lines(
    domain: &str,
    canonical: &[u8],
    tier: RiskTier,
    summary_lines: Vec<String>,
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
        summary_lines,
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
            wrap_review_line(&safe)
        })
        .collect()
}

pub(crate) fn wrap_review_line(line: &str) -> Vec<String> {
    line.chars()
        .collect::<Vec<_>>()
        .chunks(32)
        .map(|chunk| chunk.iter().collect())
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
    ConnectorCall {
        name: String,
        body: Option<String>,
    },
    GitPush {
        branch: String,
        force: bool,
    },
    GhIssueRead {
        number: u64,
    },
    GhIssueComment {
        number: u64,
        body: String,
        close: bool,
    },
    WebhookSend {
        channel: String,
        message: String,
    },
    SolanaTransfer {
        asset: String,
        amount: String,
        #[serde(default)]
        to: String,
        cluster: String,
        blockhash: Option<String>,
    },
}

/// Paths and remote are server-owned; the sandbox can supply intent fields only.
pub struct GatewayConfig {
    pub playground: PathBuf,
    pub socket: PathBuf,
    pub live: Option<LiveConfig>,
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
    transport: Box<dyn SignetTransport + Send>,
) -> Result<GatewayHandle, String> {
    let lock = crate::playground::lock_playground(&config.playground)?;
    spawn_gateway_locked(config, transport, lock)
}

pub(crate) fn spawn_gateway_locked(
    config: GatewayConfig,
    transport: Box<dyn SignetTransport + Send>,
    lock: PlaygroundLock,
) -> Result<GatewayHandle, String> {
    spawn_gateway_with_connectors_locked(config, transport, lock, None, None)
}

/// Explicit host connector paths; preserve GatewayConfig struct literals used
/// by existing callers. No connector path can be supplied over the socket.
pub fn spawn_gateway_with_connectors(
    config: GatewayConfig,
    transport: Box<dyn SignetTransport + Send>,
    connectors: Option<&Path>,
    env_path: Option<&Path>,
) -> Result<GatewayHandle, String> {
    let lock = crate::playground::lock_playground(&config.playground)?;
    spawn_gateway_with_connectors_locked(config, transport, lock, connectors, env_path)
}

pub(crate) fn spawn_gateway_with_connectors_locked(
    config: GatewayConfig,
    mut transport: Box<dyn SignetTransport + Send>,
    lock: PlaygroundLock,
    connectors: Option<&Path>,
    env_path: Option<&Path>,
) -> Result<GatewayHandle, String> {
    let path = connectors
        .map(Path::to_path_buf)
        .map(Ok)
        .unwrap_or_else(crate::connectors::default_config_path)?;
    let specs = match crate::connectors::load_connectors(&path) {
        Ok(specs) => specs,
        Err(_) if connectors.is_none() && !path.try_exists().map_err(|e| e.to_string())? => {
            Vec::new()
        }
        Err(error) => return Err(error),
    };
    let env_path = crate::live_env::config_path(env_path)?;
    use std::os::unix::fs::PermissionsExt;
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
                        dispatch(call, &config, transport.as_mut(), &audit, &specs, &env_path)
                    })();
                    let response = match result {
                        Ok(value) => serde_json::json!({"ok":true,"result":value}),
                        Err(error) => {
                            let error = match &config.live {
                                Some(live) => redact_secrets(&error, live),
                                None => error,
                            };
                            serde_json::json!({"ok":false,"error":error})
                        }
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

pub(crate) fn dispatch(
    call: GatewayCall,
    config: &GatewayConfig,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
    connectors: &[crate::connectors::ConnectorSpec],
    env_path: &Path,
) -> Result<serde_json::Value, String> {
    let dir = &config.playground;
    let live = config.live.as_ref();
    match call {
        GatewayCall::ConnectorCall { name, body } => {
            let spec = connectors
                .iter()
                .find(|spec| spec.name == name)
                .ok_or("unknown host connector")?;
            crate::connectors::execute_connector(spec, body.as_deref(), env_path, transport, audit)
        }
        GatewayCall::GitPush { branch, force } => {
            if let Some((repo, pat)) =
                live.and_then(|live| live.gh_repo.as_deref().zip(live.gh_pat.as_deref()))
            {
                let remote = format!("https://github.com/{repo}.git");
                let action =
                    git_gate::GitPush::prepare(&dir.join("work"), &remote, &branch, force)?;
                let head = git_gate::request_and_execute_git_push_with_pat(
                    &action,
                    Some(pat),
                    transport,
                    audit,
                )?;
                return Ok(
                    serde_json::json!({"head":head,"branch":branch,"challenge_id":action.challenge().challenge_id,"commit_url":git_gate::github_commit_url(&remote, &head),"live":true}),
                );
            }
            let action = git_gate::GitPush::prepare(
                &dir.join("work"),
                dir.join("remote.git").to_str().ok_or("non UTF-8 remote")?,
                &branch,
                force,
            )?;
            git_gate::request_and_execute_git_push(&action, transport, audit)
                .map(|sha| serde_json::json!({"head":sha,"branch":branch,"challenge_id":action.challenge().challenge_id,"live":false}))
        }
        GatewayCall::GhIssueRead { number } => {
            let repo = live
                .and_then(|config| config.gh_repo.as_deref())
                .unwrap_or("epicexcelsior/signet-demo");
            let pat = live.and_then(|config| config.gh_pat.as_deref());
            let view = observe_github_issue(repo, number, pat, audit)?;
            serde_json::to_value(view).map_err(|e| e.to_string())
        }
        GatewayCall::GhIssueComment {
            number,
            body,
            close,
        } => {
            let live = live.ok_or("GitHub issue writes require live configuration")?;
            let repo = live
                .gh_repo
                .as_deref()
                .ok_or("configure SIGNET_GH_REPO for GitHub issue writes")?;
            let pat = live
                .gh_pat
                .as_deref()
                .ok_or("configure SIGNET_GH_PAT for GitHub issue writes")?;
            let comment = if close && body.is_empty() {
                None
            } else {
                Some(body.as_str())
            };
            let action = gh_issue_gate::GhIssueAction::new(repo, number, comment, close)?;
            let result = gh_issue_gate::request_and_execute_gh_issue_with(
                &action,
                transport,
                audit,
                |action| gh_issue_gate::execute_github_issue_api(action, pat),
            )?;
            serde_json::to_value(result).map_err(|e| e.to_string())
        }
        GatewayCall::WebhookSend { channel, message } => {
            let live = live.ok_or("webhooks require live configuration")?;
            let url = live
                .webhook_url
                .as_deref()
                .ok_or("configure SIGNET_WEBHOOK_URL for webhook delivery")?;
            let action = webhook_gate::WebhookMessage::new(&channel, &message)?;
            let result = webhook_gate::request_and_execute_webhook_with(
                &action,
                transport,
                audit,
                |action| webhook_gate::post_webhook(url, action),
            )?;
            serde_json::to_value(result).map_err(|e| e.to_string())
        }
        GatewayCall::SolanaTransfer {
            asset,
            amount,
            to,
            cluster,
            blockhash,
        } => {
            if let Some((live, keypair)) =
                live.and_then(|live| live.solana_keypair.as_deref().map(|path| (live, path)))
            {
                let to = if to.is_empty() {
                    live.solana_recipient
                        .as_deref()
                        .ok_or("pass a recipient or configure SIGNET_SOLANA_RECIPIENT")?
                } else {
                    &to
                };
                let sender = solana_gate::read_keypair_sender(keypair)?;
                let blockhash = solana_gate::prepare_live_blockhash(
                    &live.solana_rpc,
                    &cluster,
                    blockhash.as_deref(),
                )?;
                let action = solana_gate::SolanaTransfer::new(
                    &asset,
                    &amount,
                    to,
                    &cluster,
                    sender,
                    Some(&blockhash),
                )?;
                let result = solana_gate::request_and_execute_live_solana(
                    &action,
                    keypair,
                    &live.solana_rpc,
                    transport,
                    audit,
                )?;
                return serde_json::to_value(result).map_err(|e| e.to_string());
            }
            if live.is_some() {
                return Err("Configure SIGNET_SOLANA_KEYPAIR for a live Devnet transfer.".into());
            }
            let sender = solana_gate::read_sender(&dir.join("secrets/solana-devnet.pub"))?;
            let action = solana_gate::SolanaTransfer::new(
                &asset,
                &amount,
                &to,
                &cluster,
                sender,
                blockhash.as_deref(),
            )?;
            let result = solana_gate::request_and_execute_solana_transfer(
                &action,
                &dir.join("secrets/solana-devnet.json"),
                transport,
                audit,
            )?;
            serde_json::to_value(result).map_err(|e| e.to_string())
        }
    }
}

pub(crate) fn observe_github_issue(
    repo: &str,
    number: u64,
    pat: Option<&str>,
    audit: &AuditLog,
) -> Result<gh_issue_gate::GhIssueView, String> {
    crate::live_env::validate_github_repo(repo)?;
    let canonical = serde_json::json!(["SIGNET_GH_ISSUE_READ_V1", repo, number]).to_string();
    let req = challenge(
        "gh-issue-read",
        canonical.as_bytes(),
        RiskTier::T0,
        vec![format!("GH ISSUE #{number} READ"), format!("repo: {repo}")],
    );
    let result = gh_issue_gate::read_github_issue(repo, number, pat);
    audit.append_gateway_event(
        &req,
        if result.is_ok() {
            "READ_ONLY"
        } else {
            "READ_ERROR"
        },
        false,
        result
            .as_ref()
            .err()
            .map_or("observed GitHub issue", String::as_str),
    )?;
    result
}

pub fn gateway_call(socket: &Path, call: &GatewayCall) -> Result<serde_json::Value, String> {
    let mut stream = UnixStream::connect(socket).map_err(|e| format!("gateway connect: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(match call {
            GatewayCall::GhIssueRead { .. } => 30,
            GatewayCall::ConnectorCall { .. }
            | GatewayCall::GitPush { .. }
            | GatewayCall::GhIssueComment { .. }
            | GatewayCall::WebhookSend { .. }
            | GatewayCall::SolanaTransfer { .. } => 250,
        })))
        .map_err(|e| e.to_string())?;
    writeln!(
        stream,
        "{}",
        serde_json::to_string(call).map_err(|e| e.to_string())?
    )
    .map_err(|e| e.to_string())?;
    // GitHub issue bodies can exceed the intent reader's 64 KiB cap.
    let line = read_line(&mut BufReader::new(stream), 2 * 1024 * 1024)?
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
