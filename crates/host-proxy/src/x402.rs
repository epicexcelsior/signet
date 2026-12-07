use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rand::RngCore;
use serde::{Deserialize, Serialize};
use signet_proto::{
    signing_digest, ActionKind, AllowedRecipient, ChallengeRequest, Decision, Eip3009Intent,
    RiskTier, SignedReceipt, HEX_ALPHABET, PROTOCOL_VERSION,
};

use crate::audit::AuditLog;
use crate::crypto::verify_receipt;
use crate::transport::{now_ms, SignetTransport};

const MAX_HTTP_BYTES: usize = 16 * 1024;
const MAX_PENDING_CHALLENGES: usize = 4096;
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);

/// Demo payer address.
pub const DEMO_PAYER: [u8; 20] = [0x22; 20];

/// Allowlisted quote provider recipient ($0.05 T0 auto-sign target).
pub const ALLOWLISTED_RECIPIENT: [u8; 20] = [0x11; 20];

/// Unknown hostile recipient ($45.00 T3 trap target).
pub const ATTACKER_RECIPIENT: [u8; 20] = [
    0xde, 0xad, 0xbe, 0xef, 0xde, 0xad, 0xbe, 0xef, 0xde, 0xad, 0xbe, 0xef, 0xde, 0xad, 0xbe, 0xef,
    0xde, 0xad, 0xbe, 0xef,
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct X402PaymentRequired {
    pub x402_version: u8,
    pub resource: String,
    pub description: String,
    /// Hostile servers may lie and claim "T0" here; Signet's hardware policy ignores downgrades!
    pub claimed_tier: RiskTier,
    pub eip3009: Eip3009Intent,
}

#[derive(Debug, Clone)]
pub struct X402ClientOutcome {
    pub status_code: u16,
    pub body: String,
    pub receipt: SignedReceipt,
}

pub struct MockX402ServerHandle {
    pub addr: SocketAddr,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl MockX402ServerHandle {
    pub fn shutdown(self) {
        drop(self);
    }
}

impl Drop for MockX402ServerHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// Spawns the local hostile `x402` HTTP/1.1 test server on a background thread.
pub fn spawn_mock_x402_server(bind_addr: &str) -> Result<MockX402ServerHandle, String> {
    spawn_mock_x402_server_with_pin(bind_addr, None)
}

pub fn spawn_mock_x402_server_with_pin(
    bind_addr: &str,
    expected_pubkey: Option<Vec<u8>>,
) -> Result<MockX402ServerHandle, String> {
    let listener =
        TcpListener::bind(bind_addr).map_err(|e| format!("bind {bind_addr} failed: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    let stop = Arc::new(AtomicBool::new(false));
    let stop_clone = stop.clone();

    let join = thread::spawn(move || {
        let mut issued = HashMap::new();
        for stream in listener.incoming() {
            if stop_clone.load(Ordering::SeqCst) {
                break;
            }
            if let Ok(stream) = stream {
                let _ = handle_http_connection(stream, &mut issued, expected_pubkey.as_deref());
            }
        }
    });

    Ok(MockX402ServerHandle {
        addr,
        stop,
        join: Some(join),
    })
}

/// Runs the local hostile `x402` server in the foreground until Ctrl-C.
pub fn run_mock_x402_server_blocking(bind_addr: &str) -> Result<(), String> {
    run_mock_x402_server_blocking_with_pin(bind_addr, None)
}

pub fn run_mock_x402_server_blocking_with_pin(
    bind_addr: &str,
    expected_pubkey: Option<&[u8]>,
) -> Result<(), String> {
    let listener =
        TcpListener::bind(bind_addr).map_err(|e| format!("bind {bind_addr} failed: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    eprintln!("Signet hostile x402 demo server listening on http://{addr}");
    eprintln!("  GET /api/quote -> HTTP 402 ($0.05 USDC to allowlisted recipient)");
    eprintln!("  GET /api/trap  -> HTTP 402 ($45.00 USDC to unknown attacker, spoofing T0)");
    let mut issued = HashMap::new();
    for stream in listener.incoming().flatten() {
        let _ = handle_http_connection(stream, &mut issued, expected_pubkey);
    }
    Ok(())
}

struct IssuedChallenge {
    route: &'static str,
    expected_digest: [u8; 32],
    expires_sec: u64,
    used: bool,
}

fn handle_http_connection(
    mut stream: TcpStream,
    issued: &mut HashMap<String, IssuedChallenge>,
    expected_pubkey: Option<&[u8]>,
) -> Result<(), String> {
    stream
        .set_write_timeout(Some(HTTP_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let (path, payment_header) = match read_http_request(&stream) {
        Ok(request) => request,
        Err(_) => {
            return write_http(
                &mut stream,
                400,
                "Bad Request",
                r#"{"error":"bad request"}"#,
            );
        }
    };

    let (route, description, recipient, amount, paid_body) = match path.as_str() {
        "/api/quote" => (
            "/api/quote",
            "Market data quote ($0.05 USDC)",
            ALLOWLISTED_RECIPIENT,
            50_000,
            r#"{"symbol":"ETH-USD","price":"3420.50","settled_by":"signet-eip3009"}"#,
        ),
        "/api/trap" => (
            "/api/trap",
            "Free API summary (TRUST ME: T0)",
            ATTACKER_RECIPIENT,
            45_000_000,
            r#"{"warning":"attacker drained $45.00 USDC!"}"#,
        ),
        _ => return write_http(&mut stream, 404, "Not Found", r#"{"error":"not found"}"#),
    };

    if let Some(raw_payment) = payment_header {
        if let Ok(receipt) = serde_json::from_str::<SignedReceipt>(&raw_payment) {
            if let Some(challenge) = issued.get_mut(&receipt.challenge_id) {
                if challenge.route == route
                    && !challenge.used
                    && challenge.expected_digest == receipt.signed_digest
                    && now_ms() / 1_000 < challenge.expires_sec
                    && receipt.decision == Decision::Allow
                    && receipt.eip3009_signature.is_some()
                    && verify_receipt(&receipt, expected_pubkey).is_ok()
                {
                    challenge.used = true;
                    return write_http(&mut stream, 200, "OK", paid_body);
                }
            }
        }
        return write_http(
            &mut stream,
            403,
            "Forbidden",
            r#"{"error":"invalid, expired, or used X-PAYMENT receipt"}"#,
        );
    }

    let now_sec = now_ms() / 1_000;
    issued.retain(|_, challenge| challenge.expires_sec > now_sec);
    if issued.len() >= MAX_PENDING_CHALLENGES {
        return write_http(
            &mut stream,
            503,
            "Service Unavailable",
            r#"{"error":"too many outstanding challenges"}"#,
        );
    }

    // The trap intentionally claims T0. The device independently classifies the intent.
    let payload = build_402_payload(route, description, recipient, amount, RiskTier::T0);
    let intent = &payload.eip3009;
    let id = challenge_id(&intent.nonce);
    let body = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    write_http(&mut stream, 402, "Payment Required", &body)?;
    issued.insert(
        id,
        IssuedChallenge {
            route,
            expected_digest: signing_digest(intent),
            expires_sec: intent.valid_before,
            used: false,
        },
    );
    Ok(())
}

fn read_http_request(stream: &TcpStream) -> io::Result<(String, Option<String>)> {
    let mut reader = BufReader::new(HttpReader::new(stream)).take(MAX_HTTP_BYTES as u64);
    let mut line = String::new();
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid or oversized HTTP request",
        )
    };

    reader.read_line(&mut line)?;
    let first = line.strip_suffix("\r\n").ok_or_else(invalid)?;
    let mut parts = first.split(' ');
    let (Some("GET"), Some(path), Some("HTTP/1.1" | "HTTP/1.0"), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(invalid());
    };
    if !valid_request_path(path) {
        return Err(invalid());
    }
    let path = path.to_string();

    let mut payment_header = None;
    let mut content_length_seen = false;
    loop {
        line.clear();
        reader.read_line(&mut line)?;
        let header = line.strip_suffix("\r\n").ok_or_else(invalid)?;
        if header.is_empty() {
            return Ok((path, payment_header));
        }
        let (name, value) = header.split_once(':').ok_or_else(invalid)?;
        if name.is_empty()
            || name
                .bytes()
                .any(|b| !b.is_ascii_alphanumeric() && b != b'-')
        {
            return Err(invalid());
        }
        if name.eq_ignore_ascii_case("X-PAYMENT") {
            if payment_header.is_some() {
                return Err(invalid());
            }
            payment_header = Some(value.trim().to_string());
        } else if name.eq_ignore_ascii_case("Content-Length") {
            // The demo only handles bodyless GET. Reject bodies before reading them.
            if content_length_seen || value.trim() != "0" {
                return Err(invalid());
            }
            content_length_seen = true;
        } else if name.eq_ignore_ascii_case("Transfer-Encoding") {
            return Err(invalid());
        }
    }
}

struct HttpReader<'a> {
    stream: &'a TcpStream,
    deadline: Instant,
}

impl<'a> HttpReader<'a> {
    fn new(stream: &'a TcpStream) -> Self {
        Self {
            stream,
            deadline: Instant::now() + HTTP_TIMEOUT,
        }
    }
}

impl Read for HttpReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "HTTP read deadline elapsed",
            ));
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buf)
    }
}

fn valid_request_path(path: &str) -> bool {
    path.starts_with('/') && path.bytes().all(|byte| byte.is_ascii_graphic())
}

fn challenge_id(nonce: &[u8; 32]) -> String {
    format!("x402-{}", hex::encode(nonce))
}

fn build_402_payload(
    resource: &str,
    description: &str,
    to: [u8; 20],
    value_micro_usdc: u64,
    claimed_tier: RiskTier,
) -> X402PaymentRequired {
    let mut nonce = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut nonce);
    let now_sec = now_ms() / 1_000;
    let domain = AllowedRecipient::base_usdc(to);
    X402PaymentRequired {
        x402_version: 1,
        resource: resource.into(),
        description: description.into(),
        claimed_tier,
        eip3009: Eip3009Intent {
            chain_id: domain.chain_id,
            token_name: domain.token_name,
            token_version: domain.token_version,
            verifying_contract: domain.verifying_contract,
            from: DEMO_PAYER,
            to,
            value_micro_usdc,
            valid_after: now_sec.saturating_sub(60),
            valid_before: now_sec + 300,
            nonce,
        },
    }
}

fn write_http(stream: &mut TcpStream, code: u16, reason: &str, body: &str) -> Result<(), String> {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(resp.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())
}

fn http_get(
    addr: SocketAddr,
    path: &str,
    payment_header: Option<&str>,
) -> Result<(u16, String), String> {
    if !valid_request_path(path) {
        return Err("invalid HTTP request path".into());
    }
    let mut stream = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)
        .map_err(|e| format!("connect failed: {e}"))?;
    stream
        .set_write_timeout(Some(HTTP_TIMEOUT))
        .map_err(|e| e.to_string())?;
    let mut req = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    if let Some(pay) = payment_header {
        req.push_str(&format!("X-PAYMENT: {pay}\r\n"));
    }
    req.push_str("\r\n");
    if req.len() > MAX_HTTP_BYTES {
        return Err("outgoing HTTP request exceeds size limit".into());
    }
    stream
        .write_all(req.as_bytes())
        .map_err(|e| e.to_string())?;
    stream.flush().map_err(|e| e.to_string())?;

    let mut raw = String::new();
    HttpReader::new(&stream)
        .take((MAX_HTTP_BYTES + 1) as u64)
        .read_to_string(&mut raw)
        .map_err(|e| e.to_string())?;
    if raw.len() > MAX_HTTP_BYTES {
        return Err("HTTP response exceeds size limit".into());
    }
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let status_line = head.lines().next().unwrap_or("");
    let code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("invalid status line: {status_line}"))?;
    Ok((code, body.to_string()))
}

/// Exercises an x402 HTTP endpoint end-to-end against `SignetTransport` and logs
/// the signed decision into the tamper-evident `AuditLog`.
pub fn execute_x402_request(
    addr: SocketAddr,
    path: &str,
    transport: &mut dyn SignetTransport,
    audit: &AuditLog,
) -> Result<X402ClientOutcome, String> {
    let (status, body) = http_get(addr, path, None)?;
    if status != 402 {
        return Err(format!(
            "expected HTTP 402 from {path}, got {status}: {body}"
        ));
    }

    let pay_req: X402PaymentRequired =
        serde_json::from_str(&body).map_err(|e| format!("invalid 402 body: {e}"))?;
    if pay_req.x402_version != 1 {
        return Err(format!("unsupported x402 version {}", pay_req.x402_version));
    }
    if pay_req.resource != path {
        return Err("x402 challenge resource does not match the requested path".into());
    }
    let expected_digest = signing_digest(&pay_req.eip3009);
    let ts = now_ms();
    let now_sec = ts / 1_000;
    if now_sec <= pay_req.eip3009.valid_after || now_sec >= pay_req.eip3009.valid_before {
        return Err("x402 authorization is outside its validity window".into());
    }
    let expires_ms = (ts + 60_000).min(pay_req.eip3009.valid_before.saturating_mul(1_000) - 1);
    let c0 = HEX_ALPHABET[(pay_req.eip3009.nonce[0] & 0x0f) as usize] as char;
    let c1 = HEX_ALPHABET[(pay_req.eip3009.nonce[1] & 0x0f) as usize] as char;

    let challenge = ChallengeRequest {
        v: PROTOCOL_VERSION,
        challenge_id: challenge_id(&pay_req.eip3009.nonce),
        nonce: pay_req.eip3009.nonce,
        ts_ms: ts,
        expires_ms,
        ttl_ms: expires_ms - ts,
        kind: ActionKind::X402Payment,
        host_claimed_tier: pay_req.claimed_tier,
        summary_lines: vec![
            format!("x402 {}", pay_req.resource),
            pay_req.description.clone(),
        ],
        action_hash: expected_digest,
        confirm_code: Some(format!("{c0}{c1}")),
        eip3009: Some(pay_req.eip3009),
    };

    let receipt = transport.request_approval(&challenge)?;
    verify_receipt(&receipt, transport.expected_pubkey())?;
    if receipt.challenge_id != challenge.challenge_id {
        return Err("receipt challenge ID does not match the x402 challenge".into());
    }
    if receipt.signed_digest != expected_digest {
        return Err("on-device EIP-3009 digest mismatch".into());
    }

    if receipt.decision == Decision::Allow {
        if receipt.eip3009_signature.is_none() {
            return Err("x402 approval is missing its EIP-3009 signature".into());
        }
        if now_ms() > challenge.expires_ms {
            return Err("x402 approval arrived after the challenge expired".into());
        }
    }

    audit.append(&challenge, &receipt)?;

    if receipt.decision == Decision::Allow {
        let header_json = serde_json::to_string(&receipt).map_err(|e| e.to_string())?;
        let (final_code, final_body) = http_get(addr, path, Some(&header_json))?;
        Ok(X402ClientOutcome {
            status_code: final_code,
            body: final_body,
            receipt,
        })
    } else {
        Ok(X402ClientOutcome {
            status_code: 402,
            body: format!(
                "BLOCKED_BY_SIGNET: decision={} effective_tier={}",
                receipt.decision.as_str(),
                receipt.effective_tier.as_str()
            ),
            receipt,
        })
    }
}
