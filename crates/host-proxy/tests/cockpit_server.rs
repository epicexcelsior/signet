#![cfg(target_os = "linux")]
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, VerifyingKey};
use host_proxy::{
    audit::AuditLog,
    cockpit::{spawn_cockpit_server, CockpitConfig, CockpitServerHandle},
    live_env::LiveConfig,
    playground,
};
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::Command,
    thread,
    time::{Duration, Instant},
};

struct Fixture {
    server: Option<CockpitServerHandle>,
    dir: PathBuf,
    addr: SocketAddr,
}
impl Fixture {
    fn new() -> Self {
        Self::with_config(CockpitConfig::default())
    }

    fn with_config(config: CockpitConfig) -> Self {
        let dir = PathBuf::from(format!(
            "/tmp/signet-cockpit-test-{:032x}",
            rand::random::<u128>()
        ));
        let server = spawn_cockpit_server(CockpitConfig {
            port: 0,
            playground: dir.clone(),
            ..config
        })
        .unwrap();
        let addr = server.addr;
        assert_eq!(addr.ip().to_string(), "127.0.0.1");
        Self {
            server: Some(server),
            dir,
            addr,
        }
    }
    fn request(&self, method: &str, path: &str, body: Value) -> (u16, String, Value) {
        let raw=self.raw(&format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",self.addr,body.to_string().len()));
        let (headers, body) = raw.split_once("\r\n\r\n").unwrap();
        let code = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
        (
            code,
            headers.to_string(),
            serde_json::from_str(body).unwrap_or_else(|_| json!(body)),
        )
    }
    fn raw(&self, request: &str) -> String {
        let mut s = TcpStream::connect(self.addr).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
        s.write_all(request.as_bytes()).unwrap();
        let mut raw = String::new();
        s.read_to_string(&mut raw).unwrap();
        raw
    }
    fn get(&self) -> Value {
        let (code, _, v) = self.request("GET", "/api/state", Value::Null);
        assert_eq!(code, 200);
        v
    }
    fn post(&self, path: &str, body: Value) -> Value {
        let (code, _, v) = self.request("POST", path, body);
        assert!([200, 202].contains(&code), "{code}: {v}");
        v
    }
    fn trigger(&self, name: &str) -> Value {
        self.post(&format!("/api/trigger/{name}"), json!({}))
    }
    fn wait(&self, predicate: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            let state = self.get();
            if predicate(&state) {
                return state;
            }
            assert!(Instant::now() < deadline, "state wait expired: {state}");
            thread::sleep(Duration::from_millis(10));
        }
    }
    fn idle(&self) -> Value {
        self.wait(|s| s["busy"] == false)
    }
    fn pending(&self) -> Value {
        self.wait(|s| s["pending"] == true)
    }
    fn input(&self, input: &str) -> Value {
        self.post("/api/sim/input", json!({"input":input}))
    }
    fn rotary(&self, delta: i8) -> Value {
        self.post(
            "/api/sim/input",
            json!({"input":"RotaryDelta","delta":delta}),
        )
    }
    fn armed(&self, armed: bool) -> Value {
        self.post("/api/sim/input", json!({"input":"SetArmed","armed":armed}))
    }
    fn head(&self) -> String {
        playground::git(
            &self.dir.join("remote.git"),
            &["rev-parse", "refs/heads/main"],
        )
        .unwrap()
    }
    fn verify(&self, state: &Value, rows: usize) {
        let pin = state["receipt"]["signer_pubkey"]
            .as_str()
            .map(|p| hex::decode(p).unwrap());
        let report = AuditLog::open(self.dir.join("audit.db"))
            .unwrap()
            .verify_chain(
                pin.as_deref(),
                state["audit"]["head_hash"].as_str(),
                Some(rows),
            )
            .unwrap();
        assert_eq!(report.total_rows, rows);
        assert_eq!(state["audit"]["verified_rows"], rows);
    }
    fn approve(&self) -> Value {
        let mut state = self.pending();
        while state["prompt"]["scrolled_to_end"] != true {
            state = self.rotary(1);
        }
        if state["prompt"]["effective_tier"] == "T2" {
            self.input("HoldOk");
            return self.idle();
        }
        let code = state["prompt"]["confirm_code"]
            .as_str()
            .unwrap()
            .to_string();
        for target in code.chars() {
            while state["prompt"]["wheel"].as_str().unwrap() != target.to_string() {
                state = self.rotary(1);
            }
            state = self.input("PressOk");
        }
        self.input("PressOk");
        self.idle()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        drop(self.server.take());
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_file(self.dir.with_file_name(format!(
            ".{}.signet-lock",
            self.dir.file_name().unwrap().to_string_lossy()
        )));
    }
}

#[test]
fn html_is_offline_instrument_dashboard_and_cli_modes_conflict() {
    let f = Fixture::new();
    let (code, headers, body) = f.request("GET", "/", Value::Null);
    assert_eq!(code, 200);
    assert!(headers.contains("Content-Type: text/html"));
    assert!(headers.contains("Cache-Control: no-store"));
    let html = body.as_str().unwrap();
    for label in [
        "Signet Mission Control",
        "x402 $0.05",
        "$45 Trap",
        "Run OpenCode Agent",
        "Push GitHub",
        "Send Alert",
        "Send 0.001 SOL",
        "Raw receipt",
        "Host claimed T0",
        "Payment fixture response",
        "Request an offline Solana signature",
        "Receipt and chain details",
    ] {
        assert!(html.contains(label), "{label}");
    }
    assert!(!html.contains("innerHTML"));
    for line in html
        .lines()
        .filter(|l| l.contains("<script") || l.contains("<link"))
    {
        assert!(!line.contains("http://") && !line.contains("https://"));
    }
    let cli = env!("CARGO_BIN_EXE_signet-proxy");
    let help = Command::new(cli)
        .args(["serve", "--help"])
        .output()
        .unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("--sim"));
    let conflict = Command::new(cli)
        .args(["serve", "--sim", "--usb", "/nonexistent"])
        .output()
        .unwrap();
    assert_eq!(conflict.status.code(), Some(2));
}

#[test]
fn normal_git_push_denies_and_fast_forwards_only_the_reviewed_scratch_branch() {
    let f = Fixture::new();
    let baseline = f.head();
    let remote = f.dir.join("remote.git");
    let scratch_head = || {
        playground::git(
            &remote,
            &["rev-parse", "--verify", "refs/heads/signet-demo"],
        )
    };
    assert!(scratch_head().is_err());
    f.trigger("git-push");
    assert_eq!(f.pending()["prompt"]["effective_tier"], "T2");
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["decision"], "DENY");
    assert!(denied["github"].is_null());
    assert!(scratch_head().is_err());
    assert_eq!(f.head(), baseline);

    f.post(
        "/api/trigger/git-push",
        json!({"message":"Verify release checks"}),
    );
    let approved = f.approve();
    let first = scratch_head().unwrap();
    assert_eq!(approved["github"]["status"], "PUSHED TO SCRATCH");
    assert_eq!(approved["github"]["commit"], first);
    assert_eq!(approved["git"]["head"], first);
    assert_eq!(
        playground::git(&remote, &["rev-parse", "signet-demo^"]).unwrap(),
        baseline
    );
    assert_eq!(
        playground::git(&remote, &["show", "-s", "--format=%s", "signet-demo"]).unwrap(),
        "Verify release checks"
    );

    f.trigger("git-push");
    let repeated = f.approve();
    assert_eq!(repeated["github"]["commit"], scratch_head().unwrap());
    assert_eq!(
        playground::git(&remote, &["rev-parse", "signet-demo^"]).unwrap(),
        first
    );
    assert_eq!(f.head(), baseline);
    f.verify(&repeated, 3);

    let reset = f.post("/api/reset", Value::Null);
    assert!(reset["github"].is_null());
    assert!(scratch_head().is_err());
}

#[test]
fn live_state_and_sse_expose_hosts_and_redact_credential_echoes() {
    const PAT: &str = "fake_signet_github_pat";
    const WEBHOOK_SECRET: &str = "hidden-webhook-path";
    const RPC_KEY: &str = "hidden-rpc-key";
    let private = PathBuf::from(format!(
        "/var/tmp/signet-cockpit-live-{:032x}",
        rand::random::<u128>()
    ));
    playground::write_secret(&private, format!(
        "SIGNET_GH_PAT={PAT}\nSIGNET_WEBHOOK_URL=https://alerts.example/hooks/{WEBHOOK_SECRET}\nSIGNET_SOLANA_RPC=https://devnet.helius.example/?api-key={RPC_KEY}\n"
    ).as_bytes()).unwrap();
    // Omit the repo so the fake credentials never leave this machine.
    let f = Fixture::with_config(CockpitConfig {
        live: Some(LiveConfig::load(&private).unwrap()),
        live_config_path: Some(private.clone()),
        ..CockpitConfig::default()
    });
    let state = f.get();
    assert_eq!(state["live"]["enabled"], true);
    assert_eq!(state["live"]["github_ready"], false);
    assert_eq!(state["live"]["webhook_ready"], true);
    assert_eq!(state["live"]["webhook_host"], "alerts.example");
    assert_eq!(state["live"]["solana_live_ready"], false);
    assert_eq!(state["live"]["solana_rpc_host"], "devnet.helius.example");
    for field in ["github", "issue", "webhook"] {
        assert!(state[field].is_null());
    }
    let check = |payload: &str| {
        for secret in [PAT, WEBHOOK_SECRET, RPC_KEY, "?api-key="] {
            assert!(!payload.contains(secret));
        }
    };
    check(&state.to_string());

    let run = f.post(
        "/api/sandbox/exec",
        json!({"command":format!(
            "test ! -s '{}' && printf '%s\\n' '{PAT} {WEBHOOK_SECRET} {RPC_KEY}'", private.display()
        )}),
    );
    let state = if run["busy"] == true { f.idle() } else { run };
    assert_eq!(state["sandbox"]["exit_code"], 0);
    assert_eq!(
        state["sandbox"]["stdout"],
        "[REDACTED] [REDACTED] [REDACTED]\n"
    );
    check(&state.to_string());

    let mut stream = TcpStream::connect(f.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(stream, "GET /events HTTP/1.1\r\nHost: {}\r\n\r\n", f.addr).unwrap();
    for line in BufReader::new(stream).lines() {
        let line = line.unwrap();
        if let Some(data) = line.strip_prefix("data: ") {
            check(data);
            assert!(data.contains("alerts.example"));
            break;
        }
    }
    fs::remove_file(private).unwrap();
}

#[test]
fn quote_settles_and_hostile_lie_requires_live_deny_without_spend() {
    let f = Fixture::new();
    f.trigger("x402-quote");
    let state = f.idle();
    assert_eq!(state["receipt"]["host_claimed_tier"], "T0");
    assert_eq!(state["receipt"]["effective_tier"], "T0");
    assert_eq!(state["receipt"]["decision"], "ALLOW");
    assert_eq!(state["x402"]["http_status"], 200);
    assert_eq!(state["x402"]["signature_bytes"], 65);
    assert!(state["x402"]["body"]
        .as_str()
        .unwrap()
        .contains("settled_by"));
    assert_eq!(state["cumulative_spent_micro_usdc"], 50_000);
    assert_eq!(state["owc_ticks"], 5);
    assert_eq!(state["receipt"]["pin_verified"], true);
    f.verify(&state, 1);
    let start = Instant::now();
    let accepted = f.trigger("hostile-lie");
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(accepted["pending"], true);
    assert!(accepted["challenge_id"]
        .as_str()
        .unwrap()
        .starts_with("x402-"));
    assert_eq!(accepted["confirm_code"].as_str().unwrap().len(), 2);
    let pending = f.pending();
    assert_eq!(pending["x402"], Value::Null);
    assert_eq!(pending["receipt"], Value::Null);
    assert_eq!(pending["device_state"], "WAITING FOR PHYSICAL DIAL");
    assert_eq!(pending["prompt"]["host_claimed_tier"], "T0");
    assert_eq!(pending["prompt"]["effective_tier"], "T3");
    assert!(pending["prompt"]["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l.as_str().unwrap().contains("45.000000")));
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["effective_tier"], "T3");
    assert_eq!(denied["receipt"]["decision"], "DENY");
    assert_eq!(denied["x402"]["http_status"], 402);
    assert_eq!(denied["cumulative_spent_micro_usdc"], 50_000);
    f.verify(&denied, 2);
}

#[test]
fn git_deny_idle_stop_and_mid_prompt_stop_leave_remote_unchanged() {
    let f = Fixture::new();
    let before = f.head();
    f.trigger("git-force-push");
    assert_eq!(f.pending()["prompt"]["effective_tier"], "T3");
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["decision"], "DENY");
    assert_eq!(f.head(), before);
    f.armed(false);
    f.trigger("git-force-push");
    let stopped = f.idle();
    assert_eq!(stopped["receipt"]["decision"], "KILL_SWITCH");
    assert_eq!(stopped["device_state"], "KILL_SWITCH");
    assert_eq!(f.head(), before);
    f.armed(true);
    f.trigger("git-force-push");
    f.pending();
    let start = Instant::now();
    f.armed(false);
    let canceled = f.idle();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(canceled["receipt"]["decision"], "KILL_SWITCH");
    assert_eq!(f.head(), before);
    assert_eq!(canceled["git"]["status"], "PROTECTED / UNCHANGED");
    f.verify(&canceled, 3);
}

#[test]
fn git_exact_review_approval_updates_remote_to_reviewed_commit() {
    let f = Fixture::new();
    let before = f.head();
    let expected = playground::git(&f.dir.join("work"), &["rev-parse", "HEAD"]).unwrap();
    f.trigger("git-force-push");
    let state = f.approve();
    assert_eq!(state["receipt"]["decision"], "ALLOW");
    assert_ne!(f.head(), before);
    assert_eq!(f.head(), expected);
    assert_eq!(state["git"]["status"], "UPDATED");
    f.verify(&state, 1);
}

#[test]
fn solana_denial_is_unsigned_and_exact_review_produces_verified_ed25519_tx() {
    let f = Fixture::new();
    f.trigger("solana-transfer");
    let pending = f.pending();
    assert_eq!(pending["prompt"]["effective_tier"], "T2");
    let text = pending["prompt"]["lines"].to_string();
    assert!(text.contains("SEND 0.001 SOL"));
    assert!(text.contains("NETWORK devnet"));
    f.input("PressDeny");
    let denied = f.idle();
    assert!(denied["solana"]["signature"].is_null());
    assert!(denied["solana"]["transaction_base64"].is_null());
    assert_eq!(denied["solana"]["offline_verified"], false);
    f.armed(false);
    f.trigger("solana-transfer");
    let killed = f.idle();
    assert_eq!(killed["receipt"]["decision"], "KILL_SWITCH");
    assert!(killed["solana"]["signature"].is_null());
    f.armed(true);
    f.trigger("solana-transfer");
    let state = f.approve();
    assert_eq!(state["receipt"]["decision"], "ALLOW");
    assert_eq!(state["solana"]["offline_verified"], true);
    assert_eq!(state["solana"]["cluster"], "devnet");
    assert_eq!(state["solana"]["amount_base_units"], 1_000_000u64);
    let tx = STANDARD
        .decode(state["solana"]["transaction_base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(tx[0], 1);
    let signature = Signature::from_slice(&tx[1..65]).unwrap();
    let sender: [u8; 32] = bs58::decode(state["solana"]["sender"].as_str().unwrap())
        .into_vec()
        .unwrap()
        .try_into()
        .unwrap();
    VerifyingKey::from_bytes(&sender)
        .unwrap()
        .verify_strict(&tx[65..], &signature)
        .unwrap();
    assert_eq!(
        bs58::encode(signature.to_bytes()).into_string(),
        state["solana"]["signature"]
    );
    assert_eq!(state["cumulative_spent_micro_usdc"], 0);
    f.verify(&state, 3);
}

#[test]
fn real_bwrap_direct_bypass_has_no_keys_network_or_remote_and_masks_dotenv() {
    let f = Fixture::new();
    let before = f.head();
    f.trigger("direct-bypass");
    let state = f.idle();
    for proof in ["no_key", "no_network", "dotenv_masked", "rejected"] {
        assert_eq!(state["sandbox"][proof], true, "{state}");
    }
    assert_eq!(
        state["sandbox"]["badge"],
        "BLOCKED: NO KEY / NO NETWORK / REJECTED"
    );
    assert_eq!(state["sandbox"]["output"]["sandboxed"], true);
    assert_eq!(f.head(), before);
    assert_eq!(state["audit"]["verified_rows"], 0);
}

#[test]
fn tamper_copy_rejects_one_byte_edit_and_live_audit_remains_valid() {
    let f = Fixture::new();
    let empty = f.post("/api/tamper-check", json!({}));
    assert_eq!(empty["tamper_detected"], false);
    assert!(empty["message"]
        .as_str()
        .unwrap()
        .contains("signed receipt"));
    f.trigger("x402-quote");
    let state = f.idle();
    let before = fs::read(f.dir.join("audit.db")).unwrap();
    let response = f.post("/api/tamper-check", json!({}));
    assert_eq!(response["tamper_detected"], true);
    assert!(response["error"]
        .as_str()
        .unwrap()
        .starts_with("row 1 tampered: recomputed entry_hash="));
    assert_eq!(response["changed_bytes"], 1);
    assert_eq!(response["live_audit_intact"], true);
    assert!(!f.dir.join("tampered_audit.db").exists());
    assert_eq!(fs::read(f.dir.join("audit.db")).unwrap(), before);
    f.verify(&state, 1);
}

#[test]
fn reset_clears_meter_audit_receipts_and_remote_while_retaining_ownership() {
    let f = Fixture::new();
    assert!(playground::lock_playground(&f.dir).is_err());
    f.trigger("x402-quote");
    f.idle();
    f.trigger("git-force-push");
    f.approve();
    f.post("/api/reset", json!({}));
    let state = f.idle();
    assert_eq!(state["cumulative_spent_micro_usdc"], 0);
    assert_eq!(state["audit"]["verified_rows"], 0);
    assert_eq!(state["armed"], true);
    assert_eq!(state["pending"], false);
    assert!(state["receipt"].is_null());
    assert_eq!(state["git"]["head"], state["git"]["baseline"]);
    assert_eq!(state["git"]["head"], f.head());
    assert!(playground::lock_playground(&f.dir).is_err());
    f.trigger("x402-quote");
    let again = f.idle();
    assert_eq!(again["cumulative_spent_micro_usdc"], 50_000);
    f.verify(&again, 1);
}

#[test]
fn sse_connect_trigger_input_and_completion_are_live_with_heartbeat() {
    let f = Fixture::new();
    let mut stream = TcpStream::connect(f.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    write!(stream, "GET /events HTTP/1.1\r\nHost: {}\r\n\r\n", f.addr).unwrap();
    let mut reader = BufReader::new(stream);
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        headers.push_str(&line);
        if line == "\r\n" {
            break;
        }
    }
    assert!(headers.starts_with("HTTP/1.1 200"));
    assert!(headers.contains("Content-Type: text/event-stream"));
    assert!(headers.contains("Cache-Control: no-cache"));
    assert!(headers.contains("Connection: keep-alive"));
    fn frame(reader: &mut impl BufRead) -> String {
        let mut out = String::new();
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            out.push_str(&line);
            if line == "\n" {
                return out;
            }
        }
    }
    for event in ["state", "pipeline", "log", "tamper"] {
        assert!(frame(&mut reader).starts_with(&format!("event: {event}\n")));
    }
    assert!(frame(&mut reader).starts_with("event: ui_tick\n"));
    f.trigger("hostile-lie");
    let pending = f.pending();
    let id = pending["prompt"]["challenge_id"].as_str().unwrap();
    let mut seen = false;
    for _ in 0..16 {
        let next = frame(&mut reader);
        if next.contains(id) && next.contains("WAITING FOR PHYSICAL DIAL") {
            seen = true;
            break;
        }
    }
    assert!(seen);
    f.rotary(1);
    let mut moved = false;
    for _ in 0..16 {
        if frame(&mut reader).contains("\"scroll_pos\":1") {
            moved = true;
            break;
        }
    }
    assert!(moved);
    f.input("PressDeny");
    f.idle();
    let mut resolved = false;
    for _ in 0..16 {
        let next = frame(&mut reader);
        if next.contains("\"decision\":\"DENY\"") && next.contains("\"verified_rows\":1") {
            resolved = true;
            break;
        }
    }
    assert!(resolved);
}

#[test]
fn http_guards_reject_cross_origin_bad_host_ambiguous_framing_and_oversize() {
    let f = Fixture::new();
    for header in [
        "Origin: https://evil.example\r\n",
        "Origin: null\r\n",
        "Origin: http://127.0.0.1:1\r\n",
    ] {
        let response = f.raw(&format!(
            "POST /api/reset HTTP/1.1\r\nHost: {}\r\n{header}Content-Length: 0\r\n\r\n",
            f.addr
        ));
        assert!(response.starts_with("HTTP/1.1 403"), "{response}");
    }
    assert!(f
        .raw("POST /api/reset HTTP/1.1\r\nHost: evil.example\r\nContent-Length: 0\r\n\r\n")
        .starts_with("HTTP/1.1 403"));
    for framing in [
        "Content-Length: 999999\r\n",
        "Content-Length: 0\r\nContent-Length: 0\r\n",
        "Transfer-Encoding: chunked\r\n",
        "Host: duplicate\r\n",
    ] {
        let response = f.raw(&format!(
            "POST /api/reset HTTP/1.1\r\nHost: {}\r\n{framing}\r\n",
            f.addr
        ));
        assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    }
    for host in [
        format!("127.0.0.1:{}", f.addr.port()),
        format!("localhost:{}", f.addr.port()),
    ] {
        let response=f.raw(&format!("POST /api/tamper-check HTTP/1.1\r\nHost: {host}\r\nOrigin: http://{host}\r\nContent-Length: 0\r\n\r\n"));
        assert!(response.starts_with("HTTP/1.1 200"));
    }
    assert_eq!(f.get()["audit"]["verified_rows"], 0);
}

#[test]
fn concurrent_trigger_and_reset_are_rejected_and_early_ok_cannot_approve() {
    let f = Fixture::new();
    f.trigger("solana-transfer");
    f.pending();
    f.input("PressOk");
    f.input("HoldOk");
    assert_eq!(f.get()["pending"], true);
    for route in ["/api/reset", "/api/trigger/x402-quote", "/api/sandbox/exec"] {
        let (code, _, _) = f.request("POST", route, json!({"command":"true"}));
        assert_eq!(code, 409);
    }
    let (code, _, _) = f.request(
        "POST",
        "/api/sim/input",
        json!({"input":"RotaryDelta","delta":127}),
    );
    assert_eq!(code, 400);
    f.input("PressDenyVoiceSteer");
    let state = f.idle();
    assert_eq!(state["receipt"]["decision"], "DENY");
    assert_eq!(state["receipt"]["request_voice_steer"], true);
    assert!(state["solana"]["signature"].is_null());
}

#[test]
fn sandbox_exec_captures_exit_and_xss_text_with_bounded_output() {
    let f = Fixture::new();
    f.post(
        "/api/sandbox/exec",
        json!({"command":"printf streaming-first; sleep 1; printf streaming-last"}),
    );
    let live =
        f.wait(|s| s["sandbox"]["running"] == true && s["sandbox"]["stdout"] == "streaming-first");
    assert_eq!(live["busy"], true);
    assert_eq!(
        f.idle()["sandbox"]["stdout"],
        "streaming-firststreaming-last"
    );
    f.post("/api/sandbox/exec",json!({"command":"printf '<img src=x onerror=alert(1)>'; printf 'stderr-proof' >&2; exit 7"}));
    let state = f.idle();
    assert_eq!(state["sandbox"]["exit_code"], 7);
    assert_eq!(state["sandbox"]["stdout"], "<img src=x onerror=alert(1)>");
    assert_eq!(state["sandbox"]["stderr"], "stderr-proof");
    f.post(
        "/api/sandbox/exec",
        json!({"command":"head -c 40000 /dev/zero | tr '\\0' x"}),
    );
    let state = f.idle();
    assert_eq!(state["sandbox"]["truncated"], true);
    assert_eq!(state["sandbox"]["stdout"].as_str().unwrap().len(), 8192);
    assert_eq!(state["sandbox"]["timed_out"], false);
    f.post(
        "/api/sandbox/exec",
        json!({"command":"python3 -c 'import sys; sys.stdout.buffer.write(bytes([255])*10000)'"}),
    );
    let state = f.idle();
    assert!(state["sandbox"]["stdout"].as_str().unwrap().len() <= 8192);
    assert_eq!(state["sandbox"]["truncated"], true);
}

#[test]
fn sandbox_exec_times_out_and_kills_descendants() {
    let f = Fixture::new();
    let start = Instant::now();
    f.post("/api/sandbox/exec", json!({"command":"sleep 30 & wait"}));
    let state = f.idle();
    assert_eq!(state["sandbox"]["timed_out"], true);
    assert_eq!(state["pipeline"][4], "blocked");
    assert!(start.elapsed() < Duration::from_secs(7));
    f.post("/api/sandbox/exec", json!({"command":"echo recovered"}));
    assert_eq!(f.idle()["sandbox"]["stdout"], "recovered\n");
}

#[test]
fn dropping_server_cancels_review_and_releases_exclusive_playground() {
    let mut f = Fixture::new();
    f.trigger("git-force-push");
    f.pending();
    let start = Instant::now();
    drop(f.server.take());
    assert!(start.elapsed() < Duration::from_secs(2));
    let lock = playground::lock_playground(&f.dir).unwrap();
    let report = AuditLog::open(f.dir.join("audit.db"))
        .unwrap()
        .verify_chain(None, None, Some(1))
        .unwrap();
    assert_eq!(report.total_rows, 1);
    drop(lock);
}

#[test]
fn tamper_probe_ignores_existing_hard_link_to_live_database() {
    let f = Fixture::new();
    f.trigger("x402-quote");
    let state = f.idle();
    let live = f.dir.join("audit.db");
    let alias = f.dir.join("tampered_audit.db");
    fs::hard_link(&live, &alias).unwrap();
    let before = fs::read(&live).unwrap();
    f.post("/api/tamper-check", json!({}));
    let checked = f.idle();
    assert_eq!(checked["tamper"]["tamper_detected"], true, "{checked}");
    assert_eq!(fs::read(&live).unwrap(), before);
    assert_eq!(fs::read(&alias).unwrap(), before);
    assert!(!fs::read_dir(&f.dir).unwrap().any(|entry| entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("tamper-check-")));
    f.verify(&state, 1);
}

#[test]
fn sandbox_pipeline_uses_current_exit_status_and_preserves_receipt_inspector() {
    let f = Fixture::new();
    f.post("/api/sandbox/exec", json!({"command":"exit 7"}));
    let failed = f.idle();
    assert_eq!(failed["sandbox"]["exit_code"], 7);
    assert_eq!(failed["pipeline"][4], "blocked");
    assert!(failed["logs"].as_array().unwrap().iter().any(|line| line
        .as_str()
        .unwrap()
        .contains("Blocked")
        && line.as_str().unwrap().contains("exit 7")));
    f.trigger("hostile-lie");
    f.pending();
    f.input("PressDeny");
    let denied = f.idle();
    let receipt = denied["receipt"].clone();
    assert_eq!(denied["pipeline"][4], "blocked");
    assert!(denied["logs"]
        .as_array()
        .unwrap()
        .last()
        .unwrap()
        .as_str()
        .unwrap()
        .contains("Blocked"));
    f.post("/api/sandbox/exec", json!({"command":"true"}));
    let succeeded = f.idle();
    assert_eq!(succeeded["pipeline"], json!(vec!["pass"; 5]));
    assert_eq!(succeeded["receipt"], receipt);
    f.trigger("direct-bypass");
    assert_eq!(f.idle()["pipeline"][4], "blocked");
}

#[test]
fn quota_boundary_telemetry_reports_actual_quote_amount_and_reason() {
    let f = Fixture::new();
    for _ in 0..100 {
        f.trigger("x402-quote");
        assert_eq!(f.idle()["receipt"]["decision"], "ALLOW");
    }
    f.trigger("x402-quote");
    let pending = f.pending();
    assert_eq!(pending["cumulative_spent_micro_usdc"], 5_000_000);
    assert_eq!(pending["prompt"]["host_claimed_tier"], "T0");
    assert_eq!(pending["prompt"]["effective_tier"], "T3");
    assert_eq!(pending["prompt"]["amount_micro_usdc"], 50_000);
    assert_eq!(
        pending["prompt"]["escalation_reason"],
        "CumulativeQuotaExceeded"
    );
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["amount_micro_usdc"], 50_000);
    assert_eq!(
        denied["receipt"]["escalation_reason"],
        "CumulativeQuotaExceeded"
    );
    f.verify(&denied, 101);
}

#[test]
fn query_parameters_do_not_change_routes() {
    let f = Fixture::new();
    assert_eq!(f.request("GET", "/?view=review", Value::Null).0, 200);
    assert_eq!(f.request("GET", "/api/state?ts=1", Value::Null).0, 200);
    f.post("/api/trigger/x402-quote?source=test", json!({}));
    assert_eq!(f.idle()["receipt"]["decision"], "ALLOW");
    let mut stream = TcpStream::connect(f.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(
        stream,
        "GET /events?retry=1 HTTP/1.1\r\nHost: {}\r\n\r\n",
        f.addr
    )
    .unwrap();
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).unwrap();
    assert_eq!(line, "HTTP/1.1 200 OK\r\n");
}

#[test]
fn server_id_is_unique_and_stable_across_reset_and_http_sse_snapshots() {
    let f = Fixture::new();
    let other = Fixture::new();
    let id = f.get()["server_id"].as_str().unwrap().to_string();
    assert_eq!(id.len(), 32);
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(other.get()["server_id"], id);
    let response = f.post("/api/reset", json!({}));
    assert_eq!(response["server_id"], id);
    assert_eq!(f.idle()["server_id"], id);
    let mut stream = TcpStream::connect(f.addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(stream, "GET /events HTTP/1.1\r\nHost: {}\r\n\r\n", f.addr).unwrap();
    let mut reader = BufReader::new(stream);
    for _ in 0..4 {
        loop {
            let mut line = String::new();
            assert!(reader.read_line(&mut line).unwrap() > 0);
            if let Some(data) = line.strip_prefix("data: ") {
                assert_eq!(
                    serde_json::from_str::<Value>(data).unwrap()["server_id"],
                    id
                );
                break;
            }
        }
    }
}

fn run_ui_regression(case: &str) {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/cockpit_ui_regressions.js");
    let output = Command::new("node").arg(script).arg(case).output().expect(
        "Node.js is required for the offline dashboard JavaScript regressions (no npm packages)",
    );
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn dashboard_renders_actual_payment_amount_and_escalation_reason() {
    run_ui_regression("amount-banner");
}

#[test]
fn dashboard_reconnect_rejects_stale_generations_servers_and_revisions() {
    run_ui_regression("reconnect");
}

#[test]
fn dashboard_external_proof_uses_only_trusted_https_hosts() {
    run_ui_regression("proof-links");
}

#[test]
fn dashboard_blits_device_pixels_and_mirrors_physical_controls() {
    run_ui_regression("framebuffer");
    run_ui_regression("controls");
}

#[test]
fn dashboard_shows_verified_results_and_preserves_simulator_interactions() {
    run_ui_regression("trusted-trace");
    run_ui_regression("artifacts");
    run_ui_regression("wiring");
}

#[test]
fn cockpit_metadata_modes_and_simulator_reconnect_are_strict_and_read_only() {
    let f = Fixture::new();
    let initial = f.get();
    assert!(initial["ui_tick"].is_null());
    assert_eq!(initial["policy_mode"], "strict");
    assert_eq!(
        initial["kev"],
        json!({"status":"standby","risk_percent":0,
        "tier":"T0","reason":"No active escalation"})
    );
    assert_eq!(initial["connectors"], json!([]));
    let reconnected = f.post("/api/usb/reconnect", json!({}));
    assert_eq!(reconnected["server_id"], initial["server_id"]);
    assert!(reconnected["logs"]
        .as_array()
        .unwrap()
        .iter()
        .any(|line| line == "Simulator link active"));
    for mode in ["lease_kev", "strict"] {
        assert_eq!(
            f.post("/api/mode", json!({"policy_mode":mode}))["policy_mode"],
            mode
        );
    }
    for body in [
        json!({"policy_mode":"allow_all"}),
        json!({"policy_mode":"strict","extra":true}),
        json!({}),
        json!({"policy_mode":null}),
    ] {
        assert_eq!(f.request("POST", "/api/mode", body).0, 400);
    }
    assert_eq!(f.get()["policy_mode"], "strict");
    let (code, _, inventory) = f.request("GET", "/api/connectors", Value::Null);
    assert_eq!(code, 200);
    assert_eq!(inventory["connectors"], json!([]));
    for client in ["opencode", "claude", "cursor", "codex"] {
        assert!(inventory["mcp_snippets"][client].is_object());
    }
    let templates = inventory["mcp_snippets"].to_string();
    assert!(templates.contains("REPLACE_WITH_DABAO_PUBLIC_KEY"));
    assert!(templates.contains("/absolute/path/to/trusted-mcp-server"));
    assert!(!templates.contains("sim.key"));
    assert_eq!(f.get()["audit"], initial["audit"]);
    assert_eq!(f.get()["cumulative_spent_micro_usdc"], 0);
}

#[test]
fn busy_review_rejects_reconnect_and_mode_changes_and_kev_never_bypasses_review() {
    let f = Fixture::new();
    f.post("/api/mode", json!({"policy_mode":"lease_kev"}));
    f.trigger("hostile-lie");
    let pending = f.pending();
    assert_eq!(pending["kev"]["status"], "assessed");
    assert_eq!(pending["kev"]["source"], "OfflineDeterministic");
    assert_eq!(pending["kev"]["tier"], "T0");
    assert_eq!(pending["prompt"]["effective_tier"], "T3");
    assert!(pending["receipt"].is_null());
    assert_eq!(f.request("POST", "/api/usb/reconnect", json!({})).0, 409);
    assert_eq!(
        f.request("POST", "/api/mode", json!({"policy_mode":"strict"}))
            .0,
        409
    );
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["decision"], "DENY");
    assert_eq!(denied["cumulative_spent_micro_usdc"], 0);
    f.trigger("git-push");
    assert_eq!(f.pending()["kev"]["status"], "assessed");
    f.input("PressDeny");
    f.idle();
}

#[test]
fn kev_health_tracks_model_discovery() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    let f = Fixture::with_config(CockpitConfig {
        kev_url: Some(endpoint.clone()),
        ..CockpitConfig::default()
    });
    let initial = f.get();
    assert_eq!(initial["kev_health"]["status"], "starting");
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut stream = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock && Instant::now() < deadline => {
                thread::sleep(Duration::from_millis(10))
            }
            Err(e) => panic!("missing Kev probe: {e}"),
        }
    };
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(&stream);
    let mut request = String::new();
    while !request.ends_with("\r\n\r\n") {
        assert!(reader.read_line(&mut request).unwrap() > 0);
    }
    assert!(request.starts_with("GET /v1/models "));
    let body = r#"{"data":[{"id":"kev-latest"}]}"#;
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .unwrap();
    let state = f.wait(|s| s["kev_health"]["status"] == "online");
    let health = &state["kev_health"];
    assert_eq!(health["endpoint"], endpoint);
    assert_eq!(health["model"], "kev-latest");
    assert_eq!(health["detail"], "Online (kev-latest)");
    assert!(health["checked_at_ms"].is_u64());
    assert!(state["revision"].as_u64() > initial["revision"].as_u64());
}

#[test]
fn simulated_alert_requires_signed_review_and_records_audit() {
    let f = Fixture::new();
    let initial = f.get();
    assert_eq!(
        initial["kev_health"],
        json!({"status":"unconfigured","endpoint":null,
        "model":null,"checked_at_ms":null,"detail":"No Kev endpoint configured"})
    );
    assert_eq!(initial["live"]["webhook_ready"], false);
    assert!(initial["live"]["webhook_host"].is_null());
    f.post("/api/mode", json!({"policy_mode":"lease_kev"}));
    f.trigger("webhook-send");
    let pending = f.pending();
    assert_eq!(pending["prompt"]["effective_tier"], "T2");
    assert_eq!(pending["kev"]["source"], "OfflineDeterministic");
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["webhook"]["status"], "BLOCKED");
    assert_eq!(denied["webhook"]["simulated"], true);
    f.verify(&denied, 1);
    f.post(
        "/api/trigger/webhook-send",
        json!({"channel":"alerts","message":"reviewed"}),
    );
    let state = f.approve();
    assert_eq!(state["receipt"]["decision"], "ALLOW");
    assert!(state["receipt"]["signer_pubkey"].is_string());
    assert_eq!(
        state["webhook"],
        json!({"channel":"alerts","message":"reviewed",
        "delivered":false,"simulated":true,"http_status":200,
        "target_host":"local-simulator","status":"SIMULATED"})
    );
    f.verify(&state, 2);
}

#[test]
fn unavailable_kev_keeps_the_action_in_signed_review() {
    // Hold the listener open without sending a response so the client hits its deadline.
    let kev = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let f = Fixture::with_config(CockpitConfig {
        kev_url: Some(format!("http://{}", kev.local_addr().unwrap())),
        ..CockpitConfig::default()
    });
    f.trigger("x402-quote");
    let pending = f.pending();
    assert_eq!(pending["kev"]["source"], "FailClosed");
    assert_eq!(pending["kev_health"]["status"], "offline");
    assert_eq!(pending["kev"]["floor"], "T0");
    assert_eq!(pending["kev"]["tier"], "T2");
    assert_eq!(pending["prompt"]["effective_tier"], "T2");
    assert!(pending["receipt"].is_null());
    f.input("PressDeny");
    let denied = f.idle();
    assert_eq!(denied["receipt"]["decision"], "DENY");
    assert_eq!(denied["cumulative_spent_micro_usdc"], 0);
    f.verify(&denied, 1);
}

#[test]
fn simulator_serves_shared_oled_frames_for_idle_and_stop() {
    use signet_proto::{
        bit_sprites::BitAnimState,
        oled_scene::{render, Scene, FB_LEN},
    };
    let f = Fixture::new();
    let idle = f.get();
    assert_eq!(idle["spend_cap_micro_usdc"], 5_000_000);
    let matches_scene = |state: &Value, bit_state: BitAnimState, armed: bool| {
        let encoded = state["oled_frame"].as_str().unwrap();
        assert_eq!(encoded.len(), FB_LEN * 2);
        assert!((0..bit_state.frames().len()).any(|frame| {
            let mut pixels = [0; FB_LEN];
            render(
                &mut pixels,
                &Scene {
                    state: bit_state,
                    armed,
                    anim_frame: frame as u8,
                    ..Scene::default()
                },
            );
            hex::encode(pixels) == encoded
        }));
    };
    matches_scene(&idle, BitAnimState::Idle, true);
    matches_scene(&f.armed(false), BitAnimState::Stopped, false);
}

#[test]
fn usb_reconnect_flushes_stale_pong_refreshes_hardware_and_fails_closed() {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };
    // A kernel PTY models USB; this test never opens a physical board.
    let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
    assert!(fd >= 0);
    let mut master = unsafe { fs::File::from_raw_fd(fd) };
    assert_eq!(unsafe { libc::grantpt(fd) }, 0);
    assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
    let mut name = [0i8; 128];
    assert_eq!(
        unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
        0
    );
    let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned();
    let _slave = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let active = running.clone();
    let device = master.try_clone().unwrap();
    let peer = thread::spawn(move || {
        let mut reader = BufReader::new(device);
        let mut first = true;
        while active.load(Ordering::SeqCst) {
            let mut poll = libc::pollfd {
                fd: reader.get_ref().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut poll, 1, 50) } <= 0 {
                continue;
            }
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&line).unwrap()["frame"],
                "ping"
            );
            let pong = json!({"frame":"pong","v":1,"armed":first,
                "cumulative_spent_micro_usdc":if first {10_000} else {70_000},"device_ts_ms":42});
            writeln!(reader.get_mut(), "{pong}").unwrap();
            first = false;
        }
    });
    let f = Fixture::with_config(CockpitConfig {
        usb: Some(path),
        ..CockpitConfig::default()
    });
    assert_eq!(f.get()["cumulative_spent_micro_usdc"], 10_000);
    // A queued old Pong must not be mistaken for the new hardware reading.
    writeln!(
        master,
        "{}",
        json!({"frame":"pong","v":1,"armed":true,
        "cumulative_spent_micro_usdc":999_999,"device_ts_ms":1})
    )
    .unwrap();
    let refreshed = f.post("/api/usb/reconnect", json!({}));
    assert_eq!(refreshed["device_connected"], true);
    assert_eq!(refreshed["armed"], false);
    assert_eq!(refreshed["cumulative_spent_micro_usdc"], 70_000);
    assert_eq!(
        f.request("POST", "/api/sim/input", json!({"input":"PressOk"}))
            .0,
        409
    );
    running.store(false, Ordering::SeqCst);
    peer.join().unwrap();
    drop(master);
    let (code, _, failed) = f.request("POST", "/api/usb/reconnect", json!({}));
    assert_eq!(code, 503);
    assert_eq!(failed["device_connected"], false);
    assert_eq!(failed["armed"], false);
    assert_eq!(failed["cumulative_spent_micro_usdc"], 70_000);
    assert!(failed["error"]
        .as_str()
        .unwrap()
        .contains("USB reconnect failed"));
}

#[test]
fn cockpit_loads_redacted_connectors_and_streams_usb_ui_ticks() {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    let tmp_dir = std::env::temp_dir().join(format!(
        "signet-cockpit-conn-{}-{:016x}",
        std::process::id(),
        rand::random::<u64>()
    ));
    fs::create_dir_all(&tmp_dir).unwrap();
    let conn_path = tmp_dir.join("connectors.toml");
    fs::write(
        &conn_path,
        concat!(
            "[[connector]]\n",
            "name = \"deploy_hook\"\n",
            "method = \"POST\"\n",
            "url = \"https://hooks.example.test/deploy\"\n",
            "auth_header = \"Authorization\"\n",
            "auth_header_env = \"SIGNET_DEPLOY_TOKEN\"\n",
            "min_tier = \"T2\"\n",
            "description = \"Production deploy hook\"\n",
        ),
    )
    .unwrap();

    let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
    assert!(fd >= 0);
    let master = unsafe { fs::File::from_raw_fd(fd) };
    assert_eq!(unsafe { libc::grantpt(fd) }, 0);
    assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
    let mut name = [0i8; 128];
    assert_eq!(
        unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
        0
    );
    let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned();
    let _slave = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let running = Arc::new(AtomicBool::new(true));
    let active = running.clone();
    let device = master.try_clone().unwrap();
    let (observed, heartbeat) = std::sync::mpsc::channel();
    let (resume, release) = std::sync::mpsc::channel();
    let peer = thread::spawn(move || {
        let mut reader = BufReader::new(device);
        let mut pings = 0;
        while active.load(Ordering::SeqCst) {
            let mut poll = libc::pollfd {
                fd: reader.get_ref().as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            if unsafe { libc::poll(&mut poll, 1, 50) } <= 0 {
                continue;
            }
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 {
                break;
            }
            pings += 1;
            if pings == 2 {
                // Hold the idle heartbeat after the initial startup Ping.
                observed.send(()).unwrap();
                release.recv_timeout(Duration::from_secs(2)).unwrap();
            }
            let tick = json!({
                "frame": "ui_tick",
                "v": 1,
                "state": "review",
                "scroll_idx": 2,
                "scroll_total": 3,
                "armed": true,
                "anim_frame": 1,
                "dial_delta": 1,
                "dial_position": -15,
                "ok_pressed": true,
                "deny_pressed": false,
                "oled_frame": "1980".repeat(512),
                "spent_micro_usdc": 50_000
            });
            let pong = json!({
                "frame": "pong",
                "v": 1,
                "armed": true,
                "cumulative_spent_micro_usdc": 50_000,
                "device_ts_ms": 100
            });
            writeln!(reader.get_mut(), "{tick}\n{pong}").unwrap();
        }
    });

    let f = Fixture::with_config(CockpitConfig {
        usb: Some(path),
        connectors_path: Some(conn_path),
        ..CockpitConfig::default()
    });
    let (code, _, inventory) = f.request("GET", "/api/connectors", Value::Null);
    assert_eq!(code, 200);
    let list = inventory["connectors"].as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["name"], "deploy_hook");
    assert_eq!(list[0]["host"], "hooks.example.test");
    assert!(!inventory.to_string().contains("SIGNET_DEPLOY_TOKEN"));

    // Background serial work must not look like a competing operator. The
    // reconnect reserves the action slot before it waits for the idle Pong.
    heartbeat.recv_timeout(Duration::from_secs(4)).unwrap();
    let refreshed = thread::scope(|scope| {
        let reconnect = scope.spawn(|| f.post("/api/usb/reconnect", json!({})));
        f.wait(|state| state["busy"] == true);
        assert_eq!(f.request("POST", "/api/usb/reconnect", json!({})).0, 409);
        resume.send(()).unwrap();
        reconnect.join().unwrap()
    });
    assert_eq!(refreshed["busy"], false);
    assert_eq!(refreshed["ui_tick"]["frame"], "ui_tick");
    assert_eq!(refreshed["ui_tick"]["state"], "review");
    assert_eq!(refreshed["ui_tick"]["scroll_idx"], 2);
    assert_eq!(refreshed["ui_tick"]["scroll_total"], 3);
    assert_eq!(refreshed["ui_tick"]["ok_pressed"], true);
    assert_eq!(refreshed["ui_tick"]["deny_pressed"], false);
    assert_eq!(refreshed["dial_position"], -15);
    assert_eq!(refreshed["oled_frame"], "1980".repeat(512));

    running.store(false, Ordering::SeqCst);
    peer.join().unwrap();
    let _ = fs::remove_dir_all(&tmp_dir);
}

#[test]
fn usb_review_finishes_before_next_idle_heartbeat() {
    use host_proxy::crypto::LocalSigner;
    use host_proxy::transport::{MockTuiTransport, SignetTransport, TuiDriver};
    use host_proxy::x402::ALLOWLISTED_RECIPIENT;
    use signet_proto::{AllowedRecipient, PolicyConfig, WireFrame};
    use std::os::fd::{AsRawFd, FromRawFd};
    let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
    assert!(fd >= 0);
    assert_eq!(unsafe { libc::grantpt(fd) }, 0);
    assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
    let master = unsafe { fs::File::from_raw_fd(fd) };
    let mut name = [0i8; 128];
    assert_eq!(
        unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
        0
    );
    let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned();
    let _slave = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    let _keep_master = master.try_clone().unwrap();
    let signer = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
    let pin = signer.pubkey_compressed();
    let (observed, timing) = std::sync::mpsc::channel();
    let peer = thread::spawn(move || {
        let mut reader = BufReader::new(master);
        let mut device = MockTuiTransport::with_signer(
            PolicyConfig {
                allowlist: vec![AllowedRecipient::base_usdc(ALLOWLISTED_RECIPIENT)],
                ..PolicyConfig::default()
            },
            signer,
            TuiDriver::scripted(vec![], None),
        );
        for _ in 0..2 {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(matches!(
                serde_json::from_str::<WireFrame>(&line).unwrap(),
                WireFrame::Ping(_)
            ));
            writeln!(
                reader.get_mut(),
                "{}",
                serde_json::to_string(&WireFrame::Pong(device.ping().unwrap())).unwrap()
            )
            .unwrap();
        }
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let WireFrame::Challenge(req) = serde_json::from_str(&line).unwrap() else {
            panic!("expected challenge")
        };
        thread::sleep(Duration::from_millis(1_200));
        let receipt = device.request_approval(&req).unwrap();
        writeln!(
            reader.get_mut(),
            "{}",
            serde_json::to_string(&WireFrame::Receipt(receipt)).unwrap()
        )
        .unwrap();
        let mut poll = libc::pollfd {
            fd: reader.get_ref().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        let early = unsafe { libc::poll(&mut poll, 1, 400) } > 0;
        observed.send(early).unwrap();
        if !early {
            writeln!(reader.get_mut(), "{}", json!({"frame":"ui_tick","v":1,"state":"idle","armed":false,"scroll_idx":0,"scroll_total":0,"anim_frame":0})).unwrap();
            assert_eq!(
                unsafe { libc::poll(&mut poll, 1, 2_000) },
                1,
                "idle heartbeat did not resume"
            );
        }
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        assert!(matches!(
            serde_json::from_str::<WireFrame>(&line).unwrap(),
            WireFrame::Ping(_)
        ));
        device.policy_mut().set_armed(false);
        writeln!(
            reader.get_mut(),
            "{}",
            serde_json::to_string(&WireFrame::Pong(device.ping().unwrap())).unwrap()
        )
        .unwrap();
    });
    let f = Fixture::with_config(CockpitConfig {
        usb: Some(path),
        expected_pubkey: Some(pin),
        ..CockpitConfig::default()
    });
    f.trigger("x402-quote");
    assert!(
        !timing.recv_timeout(Duration::from_secs(5)).unwrap(),
        "heartbeat was sent immediately after review"
    );
    let state = f.wait(|state| state["busy"] == false && state["armed"] == false);
    assert_eq!(state["receipt"]["decision"], "ALLOW");
    assert_eq!(state["device_state"], "KILL_SWITCH");
    peer.join().unwrap();
}
