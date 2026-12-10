#![cfg(target_os = "linux")]

use std::{
    fs,
    io::{Cursor, Read},
    os::unix::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Output, Stdio},
    time::{Duration, Instant},
};

use host_proxy::{
    audit::AuditLog,
    claude_hook::classify_bash_command,
    mcp_proxy,
    playground::reset_playground,
    solana_gate,
    transport::{MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
};
use serde_json::{json, Value};
use signet_proto::{
    ChallengeRequest, FrictionInput, HeartbeatPong, PolicyConfig, RiskTier, SignedReceipt,
    WireFrame, MAX_FRAME_BYTES,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = PathBuf::from(format!(
            "/tmp/signet-audit-fix-{:032x}",
            rand::random::<u128>()
        ));
        reset_playground(&dir).unwrap();
        Self(dir)
    }

    fn proxy(&self, server: &str) -> Child {
        Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
            .arg("mcp-proxy")
            .arg("--db")
            .arg(self.0.join("audit.db"))
            .arg("--sim-key-file")
            .arg(self.0.join("secrets/sim.key"))
            .args(["--non-interactive", "--", "python3", "-u", "-c", server])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        let _ = fs::remove_file(self.0.with_file_name(format!(
            ".{}.signet-lock",
            self.0.file_name().unwrap().to_string_lossy()
        )));
    }
}

fn finish_promptly(mut child: Child) -> Output {
    let deadline = Instant::now() + Duration::from_secs(3);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    // Also reap any deliberately stalled mock server after a failing regression.
    unsafe {
        libc::kill(-(child.id() as i32), libc::SIGKILL);
    }
    let status = status.unwrap_or_else(|| {
        child.wait().unwrap();
        panic!("proxy hung while agent stdin remained open")
    });
    let mut stdout = vec![];
    child
        .stdout
        .take()
        .unwrap()
        .read_to_end(&mut stdout)
        .unwrap();
    let mut stderr = vec![];
    child
        .stderr
        .take()
        .unwrap()
        .read_to_end(&mut stderr)
        .unwrap();
    Output {
        status,
        stdout,
        stderr,
    }
}

#[test]
fn force_push_global_git_options_remain_t3_in_both_classifiers() {
    assert_eq!(
        classify_bash_command("git -C /workspace push origin main"),
        RiskTier::T2
    );
    assert_ne!(
        classify_bash_command("git -C push status --force"),
        RiskTier::T3
    );
    for command in [
        "git -C /workspace push --force origin main",
        "git --no-pager push -f origin main",
        "git --git-dir=/tmp/repo.git --work-tree /workspace -c color.ui=false push -vf origin main",
        "git --namespace demo --bare --paginate push +main:main",
        "git -p -C/workspace --git-dir /tmp/repo.git push --force-with-lease=main origin main",
    ] {
        assert_eq!(classify_bash_command(command), RiskTier::T3, "{command}");
        assert_eq!(
            mcp_proxy::classify_tool(&json!({"name":"run_shell","arguments":{"command":command}}))
                .unwrap(),
            Some(RiskTier::T3),
            "{command}"
        );
    }
}

#[test]
fn mcp_server_failure_also_cancels_backpressured_request_writes() {
    use std::io::Write;
    let f = Fixture::new();
    let mut child =
        f.proxy("import time; time.sleep(0.1); print('not-json',flush=True); time.sleep(30)");
    let mut input = child.stdin.take().unwrap();
    let writer = std::thread::spawn(move || {
        let line = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"data":"x".repeat(60000)}}).to_string()+"\n";
        let _ = input.write_all(line.as_bytes());
        std::thread::sleep(Duration::from_millis(300));
    });
    let output = finish_promptly(child);
    writer.join().unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("upstream JSON"));
}

#[test]
fn mcp_upstream_exit_stops_open_agent_input_and_reports_status() {
    let f = Fixture::new();
    let output = finish_promptly(f.proxy("raise SystemExit(7)"));
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("exit status: 7"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn mcp_malformed_upstream_cancels_open_agent_input_and_tears_down_child() {
    let f = Fixture::new();
    let output =
        finish_promptly(f.proxy("import time; print('not-json',flush=True); time.sleep(30)"));
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("upstream JSON"));
}

#[test]
fn mcp_nonzero_exit_with_closed_agent_input_is_not_success() {
    let f = Fixture::new();
    let mut child = f.proxy("raise SystemExit(9)");
    drop(child.stdin.take());
    let output = finish_promptly(child);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("exit status: 9"));
}

fn filter(input: &str) -> (Vec<Value>, Vec<u8>) {
    let mut agent = vec![];
    let mut upstream = vec![];
    let mut transport = MockTuiTransport::new(
        PolicyConfig::default(),
        TuiDriver::scripted(vec![FrictionInput::PressDeny], None),
    );
    mcp_proxy::proxy_streams(
        &mut Cursor::new(input),
        &mut agent,
        &mut Cursor::new(""),
        &mut upstream,
        &mut transport,
        &AuditLog::open_in_memory().unwrap(),
    )
    .unwrap();
    let responses = String::from_utf8(agent)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    (responses, upstream)
}

#[test]
fn mcp_json_rpc_errors_use_valid_ids_and_standard_codes() {
    for invalid_id in [json!({}), json!([]), json!(true)] {
        let (responses, upstream) = filter(&format!(
            "{}\n",
            json!({"jsonrpc":"2.0","id":invalid_id,"method":"tools/call","params":{"name":"run_shell","arguments":{"command":"ls"}}})
        ));
        assert!(upstream.is_empty());
        assert_eq!(responses[0]["id"], Value::Null);
        assert_eq!(responses[0]["error"]["code"], -32600);
    }
    for (line, code) in [
        ("not-json\n".to_string(), -32700),
        (json!({"jsonrpc":"2.0","id":1,"method":true}).to_string()+"\n", -32600),
        (json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"run_shell","arguments":{"command":42}}}).to_string()+"\n", -32602),
        (json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"run_shell","arguments":{"command":"ls"}}}).to_string()+"\n", -32001),
    ] {
        let (responses, upstream) = filter(&line);
        assert!(upstream.is_empty()); assert_eq!(responses.len(), 1); assert_eq!(responses[0]["error"]["code"], code);
    }
}

#[test]
fn mcp_blocked_and_invalid_params_notifications_receive_no_response() {
    for arguments in [
        json!({"command":"rm -rf /workspace/x"}),
        json!({"command":42}),
    ] {
        let input = json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":"run_shell","arguments":arguments}}).to_string()+"\n";
        let (responses, upstream) = filter(&input);
        assert!(responses.is_empty());
        assert!(upstream.is_empty());
    }
}

#[derive(Default)]
struct Capture {
    challenge: Option<ChallengeRequest>,
}
impl SignetTransport for Capture {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        None
    }
    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        Err("unused".into())
    }
    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        self.challenge = Some(req.clone());
        Err("captured".into())
    }
}

#[test]
fn long_mcp_commands_keep_exact_digest_and_fit_usb_frame() {
    for command in ["x".repeat(4000), "\u{1}".repeat(4000), "🦀".repeat(4000)] {
        let value = json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"run_shell","arguments":{"command":command}}});
        let mut capture = Capture::default();
        mcp_proxy::proxy_streams(
            &mut Cursor::new(value.to_string() + "\n"),
            &mut vec![],
            &mut Cursor::new(""),
            &mut vec![],
            &mut capture,
            &AuditLog::open_in_memory().unwrap(),
        )
        .unwrap();
        let req = capture.challenge.unwrap();
        assert_eq!(
            req.action_hash,
            signet_proto::keccak256(json!(["SIGNET_MCP_CALL_V1", value]).to_string().as_bytes())
        );
        assert!(req.summary_lines.join("").contains("(truncated)"));
        let frame = UsbSerialTransport::encode_ndjson_frame(&WireFrame::Challenge(req)).unwrap();
        assert!(frame.len() <= MAX_FRAME_BYTES);
    }
}

#[test]
fn invalid_broadcast_cli_options_stop_before_approval_or_secret_access() {
    let f = Fixture::new();
    for (cluster, hash) in [
        ("testnet", Some(bs58::encode([7; 32]).into_string())),
        ("devnet", None),
        ("devnet", Some(bs58::encode([0; 32]).into_string())),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_signet-proxy"));
        cmd.args([
            "solana-gate",
            "--asset",
            "SOL",
            "--amount",
            "0.01",
            "--to",
            "9hSR6S7WPtxmTojgo6GG3k4yDPecgJY292j7xrsUGWBu",
            "--cluster",
            cluster,
            "--broadcast-devnet",
            "--non-interactive",
        ])
        .arg("--keypair")
        .arg(f.0.join("missing-keypair.json"))
        .arg("--sim-key-file")
        .arg(f.0.join("secrets/sim.key"))
        .arg("--db")
        .arg(f.0.join("audit.db"));
        if let Some(hash) = hash {
            cmd.arg("--blockhash").arg(hash);
        }
        let out = cmd.output().unwrap();
        assert!(!out.status.success());
        assert!(
            String::from_utf8_lossy(&out.stderr).contains("broadcast requires"),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let db = rusqlite::Connection::open(f.0.join("audit.db")).unwrap();
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM gateway_events", [], |row| row
            .get::<_, u64>(0))
            .unwrap(),
        0
    );
}

fn solana_action(f: &Fixture, cluster: &str, hash: Option<&str>) -> solana_gate::SolanaTransfer {
    solana_gate::SolanaTransfer::new(
        "SOL",
        "0.01",
        "9hSR6S7WPtxmTojgo6GG3k4yDPecgJY292j7xrsUGWBu",
        cluster,
        solana_gate::read_sender(&f.0.join("secrets/solana-devnet.pub")).unwrap(),
        hash,
    )
    .unwrap()
}

#[test]
fn invalid_broadcast_library_intent_never_requests_approval() {
    let f = Fixture::new();
    let hash = bs58::encode([7; 32]).into_string();
    for action in [
        solana_action(&f, "devnet", None),
        solana_action(&f, "testnet", Some(&hash)),
    ] {
        let mut capture = Capture::default();
        let result = solana_gate::request_and_execute_solana_with_submission(
            &action,
            &f.0.join("missing.json"),
            &mut capture,
            &AuditLog::open_in_memory().unwrap(),
            true,
            |_, _| panic!("must not submit"),
        );
        assert!(result.is_err());
        assert!(capture.challenge.is_none());
    }
}

#[test]
fn failed_broadcast_preserves_signed_wire_and_signature_before_returning_error() {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use ed25519_dalek::{Signature, VerifyingKey};
    let f = Fixture::new();
    let hash = bs58::encode([7; 32]).into_string();
    let action = solana_action(&f, "devnet", Some(&hash));
    let mut inputs =
        vec![FrictionInput::RotaryDelta(1); action.challenge().summary_lines.len() - 1];
    inputs.push(FrictionInput::HoldOk);
    let mut transport =
        MockTuiTransport::new(PolicyConfig::default(), TuiDriver::scripted(inputs, None));
    let outcome = solana_gate::request_and_execute_solana_with_submission(
        &action,
        &f.0.join("secrets/solana-devnet.json"),
        &mut transport,
        &AuditLog::open_in_memory().unwrap(),
        true,
        |_, signed| {
            assert!(!signed.signature.is_empty());
            Err("mock RPC unavailable".into())
        },
    )
    .unwrap();
    let mut output = Vec::new();
    let error = outcome.write_json(&mut output).unwrap_err();
    assert!(error.contains("mock RPC unavailable"));
    let json: Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(json["broadcast_status"], "error");
    assert_eq!(json["broadcast_error"], "mock RPC unavailable");
    let wire = STANDARD
        .decode(json["transaction_base64"].as_str().unwrap())
        .unwrap();
    assert_eq!(
        bs58::decode(json["signature"].as_str().unwrap())
            .into_vec()
            .unwrap(),
        wire[1..65]
    );
    VerifyingKey::from_bytes(&solana_gate::decode32(json["sender"].as_str().unwrap()).unwrap())
        .unwrap()
        .verify_strict(&wire[65..], &Signature::from_slice(&wire[1..65]).unwrap())
        .unwrap();
}

#[test]
fn playground_unlock_does_not_wait_for_a_forked_child_to_exec() {
    use std::io::Write;
    use std::os::fd::FromRawFd;
    let f = Fixture::new();
    let lock = host_proxy::playground::lock_playground(&f.0).unwrap();
    let mut pipe = [-1; 2];
    assert_eq!(
        unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC) },
        0
    );
    let pid = unsafe { libc::fork() };
    assert!(pid >= 0);
    if pid == 0 {
        // Only async-signal-safe operations in the post-fork child of a threaded test.
        unsafe {
            libc::close(pipe[1]);
            let mut byte = 0u8;
            libc::read(pipe[0], (&mut byte as *mut u8).cast(), 1);
            libc::_exit(0);
        }
    }
    unsafe {
        libc::close(pipe[0]);
    }
    let mut wake = unsafe { fs::File::from_raw_fd(pipe[1]) };
    drop(lock);
    let reacquired = host_proxy::playground::lock_playground(&f.0);
    wake.write_all(b"x").unwrap();
    let mut status = 0;
    assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid);
    assert!(
        reacquired.is_ok(),
        "lock ownership outlived its parent guard"
    );
}
