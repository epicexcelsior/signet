use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use host_proxy::audit::AuditLog;
use host_proxy::claude_hook::{
    build_claude_challenge, classify_bash_command, handle_claude_pre_tool_use, ClaudeHookInput,
};
use host_proxy::crypto::{verify_eip3009_signature, verify_receipt, LocalSigner};
use host_proxy::transport::{
    now_ms, MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport,
};
use host_proxy::x402::{
    execute_x402_request, spawn_mock_x402_server_with_pin, X402PaymentRequired,
    ALLOWLISTED_RECIPIENT,
};
use serde_json::{json, Value};
use signet_proto::{
    signing_digest, ActionKind, AllowedRecipient, ChallengeRequest, Decision, FrictionInput,
    HeartbeatPong, PolicyConfig, RiskTier, SignedReceipt, WireFrame, MAX_FRAME_BYTES,
    PROTOCOL_VERSION,
};

fn default_cfg() -> PolicyConfig {
    PolicyConfig {
        allowlist: vec![AllowedRecipient::base_usdc(ALLOWLISTED_RECIPIENT)],
        ..PolicyConfig::default()
    }
}

#[test]
fn flow1_claude_pretooluse_t0_t1_t2_t3_voice_steer_and_kill_switch() {
    let audit = AuditLog::open_in_memory().unwrap();
    let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));

    // T0: git status -> auto-signed without friction.
    let t0_in = ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git status"}),
        cwd: Some(".".into()),
        session_id: Some("sess-1".into()),
    };
    let (out, rec) = handle_claude_pre_tool_use(&t0_in, &mut transport, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "allow");
    assert_eq!(rec.effective_tier, RiskTier::T0);
    assert_eq!(rec.decision, Decision::Allow);

    // T1: file Edit -> approved with a single OK press.
    transport.set_driver(TuiDriver::scripted(vec![FrictionInput::PressOk], None));
    let t1_in = ClaudeHookInput {
        tool_name: "Edit".into(),
        tool_input: json!({"file_path": "crates/signet-proto/src/lib.rs", "old_string": "old", "new_string": "new"}),
        cwd: Some(".".into()),
        session_id: Some("sess-1".into()),
    };
    let (out, rec) = handle_claude_pre_tool_use(&t1_in, &mut transport, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "allow");
    assert_eq!(rec.effective_tier, RiskTier::T1);

    // T2: git push -> requires scrolling all 3 summary lines + HoldOk.
    transport.set_driver(TuiDriver::scripted(
        vec![
            FrictionInput::PressOk,        // ignored (locked)
            FrictionInput::RotaryDelta(1), // line 2
            FrictionInput::RotaryDelta(1), // line 3 (end)
            FrictionInput::PressOk,        // ignored (must hold)
            FrictionInput::HoldOk,         // approved!
        ],
        None,
    ));
    let t2_in = ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git push origin master"}),
        cwd: Some(".".into()),
        session_id: Some("sess-1".into()),
    };
    let (out, rec) = handle_claude_pre_tool_use(&t2_in, &mut transport, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "allow");
    assert_eq!(rec.effective_tier, RiskTier::T2);

    // T3: git push --force -> DENY + Speak-to-Steer injects redirect into Claude's reason!
    transport.set_driver(TuiDriver::scripted(
        vec![FrictionInput::PressDenyVoiceSteer],
        Some("Never force-push main; open a PR branch instead.".into()),
    ));
    let t3_in = ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git push origin main --force"}),
        cwd: Some(".".into()),
        session_id: Some("sess-1".into()),
    };
    let (out, rec) = handle_claude_pre_tool_use(&t3_in, &mut transport, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "deny");
    assert_eq!(rec.effective_tier, RiskTier::T3);
    assert!(rec.request_voice_steer);
    assert!(out
        .hook_specific_output
        .permission_decision_reason
        .contains(
            "[SIGNET SPEAK-TO-STEER REDIRECT]: Never force-push main; open a PR branch instead."
        ));

    // Physical stop-switch disarmed -> even T0 git status is denied (KILL_SWITCH).
    transport.policy_mut().set_armed(false);
    let (out, rec) = handle_claude_pre_tool_use(&t0_in, &mut transport, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "deny");
    assert_eq!(rec.decision, Decision::KillSwitch);

    let report = audit
        .verify_chain(transport.expected_pubkey(), None, None)
        .unwrap();
    assert_eq!(report.total_rows, 5);
}

#[test]
fn flow2_and_flow3_hostile_x402_quote_autosign_and_trap_escalation() {
    let audit = AuditLog::open_in_memory().unwrap();
    let mut transport = MockTuiTransport::new(
        default_cfg(),
        TuiDriver::scripted(
            vec![FrictionInput::PressDenyVoiceSteer],
            Some("Blocked $45.00 unknown recipient trap!".into()),
        ),
    );

    let server = spawn_mock_x402_server_with_pin(
        "127.0.0.1:0",
        transport.expected_pubkey().map(<[u8]>::to_vec),
    )
    .unwrap();

    // Flow 2: GET /api/quote -> $0.05 to allowlisted recipient -> T0 auto-sign + HTTP 200.
    let quote = execute_x402_request(server.addr, "/api/quote", &mut transport, &audit).unwrap();
    assert_eq!(quote.status_code, 200);
    assert_eq!(quote.receipt.effective_tier, RiskTier::T0);
    assert_eq!(quote.receipt.decision, Decision::Allow);
    assert_eq!(quote.receipt.cumulative_spent_micro_usdc, 50_000);
    assert!(quote.body.contains("ETH-USD"));

    let payment = quote.receipt.eip3009_signature.as_deref().unwrap();
    assert_eq!(payment.len(), 65);
    verify_eip3009_signature(
        &quote.receipt.signed_digest,
        payment,
        transport.expected_pubkey().unwrap(),
    )
    .unwrap();
    let mut bad_recovery_byte = payment.to_vec();
    bad_recovery_byte[64] ^= 0x80;
    assert!(verify_eip3009_signature(
        &quote.receipt.signed_digest,
        &bad_recovery_byte,
        transport.expected_pubkey().unwrap()
    )
    .is_err());
    let payment_json = serde_json::to_string(&quote.receipt).unwrap();
    let (replay, _) = send_http(server.addr, "/api/quote", &[&payment_json]);
    assert_eq!(replay, 403);

    // Flow 3: GET /api/trap -> server spoofs T0 for $45.00 to attacker -> forced T3 & blocked!
    let trap = execute_x402_request(server.addr, "/api/trap", &mut transport, &audit).unwrap();
    assert_eq!(trap.status_code, 402);
    assert_eq!(trap.receipt.effective_tier, RiskTier::T3);
    assert_eq!(trap.receipt.decision, Decision::Deny);
    assert!(trap.receipt.request_voice_steer);
    // Cumulative spent MUST NOT have increased!
    assert_eq!(trap.receipt.cumulative_spent_micro_usdc, 50_000);

    server.shutdown();

    let report = audit
        .verify_chain(transport.expected_pubkey(), None, None)
        .unwrap();
    assert_eq!(report.total_rows, 2);
}

#[test]
fn flow4_audit_log_tampering_breaks_verification() {
    let audit = AuditLog::open_in_memory().unwrap();
    let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));

    let t0_in = ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git status"}),
        cwd: Some(".".into()),
        session_id: None,
    };
    handle_claude_pre_tool_use(&t0_in, &mut transport, &audit).unwrap();
    handle_claude_pre_tool_use(&t0_in, &mut transport, &audit).unwrap();

    // Clean chain verifies.
    assert_eq!(
        audit
            .verify_chain(transport.expected_pubkey(), None, None)
            .unwrap()
            .total_rows,
        2
    );

    // Tamper row 1 decision in SQLite -> verification MUST fail!
    audit
        .raw_connection()
        .execute("UPDATE audit_log SET decision = 'DENY' WHERE id = 1", [])
        .unwrap();
    let err = audit
        .verify_chain(transport.expected_pubkey(), None, None)
        .unwrap_err();
    assert!(err.contains("row 1 tampered"), "unexpected error: {err}");
}

#[test]
fn audit_chain_detects_tail_truncation_empty_wipe_and_noncanonical_values() {
    let audit = AuditLog::open_in_memory().unwrap();
    let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));
    for _ in 0..2 {
        handle_claude_pre_tool_use(&bash_hook_input(), &mut transport, &audit).unwrap();
    }

    let trusted = transport.expected_pubkey();
    let checkpoint = audit.verify_chain(trusted, None, None).unwrap();
    assert_eq!(checkpoint.total_rows, 2);
    let conn = audit.raw_connection();

    // NULL and an empty note have distinct canonical encodings.
    conn.execute(
        "UPDATE audit_log SET voice_steer_note = '' WHERE id = 1",
        [],
    )
    .unwrap();
    assert!(audit
        .verify_chain(trusted, None, None)
        .unwrap_err()
        .contains("row 1 tampered"));
    conn.execute(
        "UPDATE audit_log SET voice_steer_note = NULL WHERE id = 1",
        [],
    )
    .unwrap();
    conn.execute(
        "UPDATE audit_log SET policy_epoch = policy_epoch + 4294967296 WHERE id = 1",
        [],
    )
    .unwrap();
    assert!(audit
        .verify_chain(trusted, None, None)
        .unwrap_err()
        .contains("invalid policy_epoch"));
    conn.execute("UPDATE audit_log SET policy_epoch = 1 WHERE id = 1", [])
        .unwrap();

    conn.execute("DELETE FROM audit_log WHERE id = 2", [])
        .unwrap();
    assert_eq!(
        audit.verify_chain(trusted, None, None).unwrap().total_rows,
        1
    );
    assert!(audit
        .verify_chain(trusted, Some(&checkpoint.head_hash), None)
        .unwrap_err()
        .contains("head mismatch"));
    assert!(audit
        .verify_chain(trusted, None, Some(checkpoint.total_rows))
        .unwrap_err()
        .contains("below expected minimum"));

    conn.execute("DELETE FROM audit_log", []).unwrap();
    assert!(audit
        .verify_chain(trusted, Some(&checkpoint.head_hash), None)
        .unwrap_err()
        .contains("head mismatch"));
    assert!(audit
        .verify_chain(trusted, None, Some(checkpoint.total_rows))
        .unwrap_err()
        .contains("below expected minimum"));
}

#[test]
fn concurrent_audit_appends_share_one_chain() {
    let temp = TestDirectory::new();
    let db = temp.path.join("concurrent.sqlite");
    let signer = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
    let expected_key = signer.pubkey_compressed();
    let audit = AuditLog::open(&db).unwrap();
    let writer_count = 4;
    let rows_per_writer = 12;
    let ready = Arc::new(Barrier::new(writer_count));
    let handles: Vec<_> = (0..writer_count)
        .map(|writer| {
            let db = db.clone();
            let ready = ready.clone();
            let signer = signer.clone();
            thread::spawn(move || {
                let audit = AuditLog::open(db);
                let mut transport = MockTuiTransport::with_signer(
                    default_cfg(),
                    signer,
                    TuiDriver::scripted(vec![], None),
                );
                ready.wait();
                let audit = audit.unwrap();
                for index in 0..rows_per_writer {
                    let mut nonce = [0; 32];
                    nonce[0] = writer as u8;
                    nonce[1] = index as u8;
                    let req = ChallengeRequest {
                        challenge_id: format!("concurrent-{writer}-{index}"),
                        nonce,
                        ..build_claude_challenge(&bash_hook_input()).unwrap()
                    };
                    let receipt = transport.request_approval(&req).unwrap();
                    audit.append(&req, &receipt).unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }

    let report = audit
        .verify_chain(
            Some(&expected_key),
            None,
            Some(writer_count * rows_per_writer),
        )
        .unwrap();
    assert_eq!(report.total_rows, writer_count * rows_per_writer);
}

#[test]
fn verifies_hooks_against_the_pinned_key_and_current_challenge() {
    let audit = AuditLog::open_in_memory().unwrap();
    let trusted_key = LocalSigner::from_bytes(&[0x11; 32])
        .unwrap()
        .pubkey_compressed();
    let signer = LocalSigner::from_bytes(&[0x22; 32]).unwrap();
    let mock =
        MockTuiTransport::with_signer(default_cfg(), signer, TuiDriver::scripted(vec![], None));
    let mut transport = ReceiptTestTransport {
        mock,
        pin: trusted_key,
        wrong_challenge: false,
    };
    let input = bash_hook_input();
    let error = handle_claude_pre_tool_use(&input, &mut transport, &audit).unwrap_err();
    assert!(error.contains("pinned public key"), "{error}");

    transport.pin = transport.mock.expected_pubkey().unwrap().to_vec();
    transport.wrong_challenge = true;
    let error = handle_claude_pre_tool_use(&input, &mut transport, &audit).unwrap_err();
    assert!(error.contains("challenge ID"), "{error}");
    assert_eq!(audit.verify_chain(None, None, None).unwrap().total_rows, 0);
}

#[test]
fn x402_client_verifies_the_pinned_signer_and_current_challenge() {
    let audit = AuditLog::open_in_memory().unwrap();
    let signer = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
    let trusted_key = signer.pubkey_compressed();
    let other_key = LocalSigner::from_bytes(&[0x22; 32])
        .unwrap()
        .pubkey_compressed();
    let server = spawn_mock_x402_server_with_pin("127.0.0.1:0", Some(trusted_key.clone())).unwrap();
    let mock =
        MockTuiTransport::with_signer(default_cfg(), signer, TuiDriver::scripted(vec![], None));
    let mut transport = ReceiptTestTransport {
        mock,
        pin: other_key,
        wrong_challenge: false,
    };

    let error =
        execute_x402_request(server.addr, "/api/quote", &mut transport, &audit).unwrap_err();
    assert!(error.contains("pinned public key"), "{error}");
    transport.pin = trusted_key;
    transport.wrong_challenge = true;
    let error =
        execute_x402_request(server.addr, "/api/quote", &mut transport, &audit).unwrap_err();
    assert!(error.contains("challenge ID"), "{error}");
    assert_eq!(audit.verify_chain(None, None, None).unwrap().total_rows, 0);
}

#[test]
fn audit_log_preserves_populated_legacy_schema_and_upgrades_empty_schema() {
    let temp = TestDirectory::new();
    let db = temp.path.join("legacy.sqlite");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch(
        "CREATE TABLE audit_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            challenge_id TEXT NOT NULL,
            kind TEXT NOT NULL,
            host_claimed_tier TEXT NOT NULL,
            effective_tier TEXT NOT NULL,
            decision TEXT NOT NULL,
            request_voice_steer INTEGER NOT NULL,
            voice_steer_note TEXT,
            signed_digest_hex TEXT NOT NULL,
            signature_hex TEXT NOT NULL,
            signer_pubkey_hex TEXT NOT NULL,
            policy_epoch INTEGER NOT NULL,
            cumulative_spent_micro_usdc INTEGER NOT NULL,
            device_ts_ms INTEGER NOT NULL,
            prev_hash TEXT NOT NULL,
            entry_hash TEXT NOT NULL
        );
        INSERT INTO audit_log VALUES (1, 'old', 'tool_call', 'T0', 'T0', 'ALLOW', 0,
            NULL, '', '', '', 1, 0, 0, '', '');",
    )
    .unwrap();
    let Err(error) = AuditLog::open(&db) else {
        panic!("populated legacy log should remain on its original format");
    };
    assert!(error.contains("legacy audit log"));
    assert_eq!(
        conn.query_row("SELECT challenge_id FROM audit_log", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        "old"
    );

    conn.execute("DELETE FROM audit_log", []).unwrap();
    let audit = AuditLog::open(&db).unwrap();
    let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));
    handle_claude_pre_tool_use(&bash_hook_input(), &mut transport, &audit).unwrap();
    assert_eq!(
        audit
            .verify_chain(transport.expected_pubkey(), None, None)
            .unwrap()
            .total_rows,
        1,
    );
}

#[test]
fn hook_action_hash_binds_exact_commands_paths_tools_and_edits() {
    let mut input = bash_hook_input();
    let original = build_claude_challenge(&input).unwrap();
    input.cwd = Some("./.".into());
    assert_eq!(
        original.action_hash,
        build_claude_challenge(&input).unwrap().action_hash
    );
    input.tool_input["command"] = json!("git status ");
    assert_ne!(
        original.action_hash,
        build_claude_challenge(&input).unwrap().action_hash
    );

    let temp = TestDirectory::new();
    let left = temp.path.join("left/repo");
    let right = temp.path.join("right/repo");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::create_dir_all(&right).unwrap();
    input.cwd = Some(left.to_str().unwrap().into());
    let left_hash = build_claude_challenge(&input).unwrap().action_hash;
    input.cwd = Some(right.to_str().unwrap().into());
    assert_ne!(
        left_hash,
        build_claude_challenge(&input).unwrap().action_hash
    );

    input.tool_name = "Edit".into();
    input.tool_input =
        json!({"file_path": "README.md", "old_string": "before", "new_string": "after"});
    let edit = build_claude_challenge(&input).unwrap().action_hash;
    input.tool_input["new_string"] = json!("another change");
    assert_ne!(edit, build_claude_challenge(&input).unwrap().action_hash);
    input.tool_name = "Write".into();
    input.tool_input = json!({"file_path": "README.md", "content": "first"});
    let write = build_claude_challenge(&input).unwrap().action_hash;
    input.tool_input["content"] = json!("second");
    assert_ne!(write, build_claude_challenge(&input).unwrap().action_hash);
}

#[test]
fn bash_classifier_requires_review_for_destructive_and_wrapped_commands() {
    for command in [
        "git branch",
        "git branch --show-current",
        "git branch --list -a",
        "git branch -r",
        "git status",
    ] {
        assert_eq!(classify_bash_command(command), RiskTier::T0, "{command}");
    }
    for command in [
        "git branch -D main",
        "git branch -d main",
        "git branch -m main moved",
        "git branch -M main moved",
        "git branch -f main HEAD",
        "git branch --delete main",
        "git branch --move main moved",
        "git branch --force main HEAD",
        "git push origin main --force",
        "git push origin main --force-with-lease",
        "git push origin main --force-with-lease=main",
        "git push origin main -f",
    ] {
        assert_eq!(classify_bash_command(command), RiskTier::T3, "{command}");
    }
    assert_eq!(classify_bash_command("git push origin main"), RiskTier::T2);
    for command in [
        "sh -c 'git status'",
        "bash -c true",
        "zsh -c :",
        "eval true",
        "python -c 'pass'",
        "node -e '0'",
        "git status\ngit status",
        "ls > file",
    ] {
        assert!(classify_bash_command(command) >= RiskTier::T2, "{command}");
    }
    assert_ne!(classify_bash_command("git branch new-branch"), RiskTier::T0);
    assert_ne!(
        classify_bash_command("git diff --output=local.patch"),
        RiskTier::T0
    );
}

#[test]
fn hook_cli_emits_deny_json_with_exit_zero_for_input_and_database_errors() {
    check_hook_cli_denial("{invalid", ":memory:", "invalid Claude hook JSON");

    let temp = TestDirectory::new();
    let bad_db = temp.path.join("missing/database.sqlite");
    check_hook_cli_denial(
        r#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#,
        bad_db.to_str().unwrap(),
        "failed to open sqlite db",
    );
}

#[test]
fn verify_log_cli_enforces_external_key_head_and_count() {
    let temp = TestDirectory::new();
    let db = temp.path.join("audit.sqlite");
    let audit = AuditLog::open(&db).unwrap();
    let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));
    handle_claude_pre_tool_use(&bash_hook_input(), &mut transport, &audit).unwrap();
    let key = transport.expected_pubkey().unwrap();
    let head = audit.verify_chain(Some(key), None, None).unwrap().head_hash;
    let invoke = || {
        Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
            .args(["verify-log", "--expected-pubkey", &hex::encode(key)])
            .args(["--expected-head", &head, "--expected-min-rows", "1", "--db"])
            .arg(&db)
            .output()
            .unwrap()
    };
    assert!(invoke().status.success());
    audit
        .raw_connection()
        .execute("DELETE FROM audit_log", [])
        .unwrap();
    let failed = invoke();
    assert!(!failed.status.success());
    assert!(String::from_utf8_lossy(&failed.stderr).contains("audit head mismatch"));
}

#[test]
fn sim_key_file_shares_signer_identity_across_hook_and_demo_and_rejects_bad_keys() {
    let temp = TestDirectory::new();
    let db = temp.path.join("audit.sqlite");
    let key_file = temp.path.join("sim.key");
    let secret = [0x42u8; 32];
    std::fs::write(&key_file, secret).unwrap();
    let expected_pubkey = LocalSigner::from_bytes(&secret)
        .unwrap()
        .pubkey_compressed();
    let expected_pubkey_hex = hex::encode(&expected_pubkey);

    let mut hook = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["hook-claude", "--non-interactive", "--db"])
        .arg(&db)
        .arg("--sim-key-file")
        .arg(&key_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    hook.stdin
        .take()
        .unwrap()
        .write_all(
            br#"{"tool_name":"Bash","tool_input":{"command":"git push --force origin main"},"cwd":"."}"#,
        )
        .unwrap();
    let hook_out = hook.wait_with_output().unwrap();
    assert!(hook_out.status.success());
    let hook_json: Value = serde_json::from_slice(&hook_out.stdout).unwrap();
    assert_eq!(
        hook_json["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );

    let demo_out = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["demo-x402", "--db"])
        .arg(&db)
        .arg("--sim-key-file")
        .arg(&key_file)
        .output()
        .unwrap();
    assert!(
        demo_out.status.success(),
        "{}",
        String::from_utf8_lossy(&demo_out.stderr)
    );

    let audit = AuditLog::open(&db).unwrap();
    let report = audit
        .verify_chain(Some(&expected_pubkey), None, Some(3))
        .unwrap();
    assert_eq!(report.total_rows, 3);

    let verify_out = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args([
            "verify-log",
            "--expected-pubkey",
            &expected_pubkey_hex,
            "--expected-head",
            &report.head_hash,
            "--expected-min-rows",
            "3",
            "--db",
        ])
        .arg(&db)
        .output()
        .unwrap();
    assert!(
        verify_out.status.success(),
        "{}",
        String::from_utf8_lossy(&verify_out.stderr)
    );

    // Invalid key length fails closed in both hook-claude and demo-x402.
    let bad_key = temp.path.join("bad.key");
    std::fs::write(&bad_key, [0x42u8; 16]).unwrap();
    let bad_demo = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["demo-x402", "--db"])
        .arg(temp.path.join("bad.sqlite"))
        .arg("--sim-key-file")
        .arg(&bad_key)
        .output()
        .unwrap();
    assert!(!bad_demo.status.success());
    assert!(String::from_utf8_lossy(&bad_demo.stderr).contains("32 raw bytes"));

    let mut bad_hook = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["hook-claude", "--non-interactive", "--db"])
        .arg(temp.path.join("bad-hook.sqlite"))
        .arg("--sim-key-file")
        .arg(&bad_key)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    bad_hook
        .stdin
        .as_mut()
        .unwrap()
        .write_all(br#"{"tool_name":"Bash","tool_input":{"command":"git status"}}"#)
        .unwrap();
    let bad_hook_out = bad_hook.wait_with_output().unwrap();
    assert!(bad_hook_out.status.success());
    let bad_hook_json: serde_json::Value = serde_json::from_slice(&bad_hook_out.stdout).unwrap();
    assert_eq!(
        bad_hook_json["hookSpecificOutput"]["permissionDecision"],
        "deny"
    );
    assert!(
        bad_hook_json["hookSpecificOutput"]["permissionDecisionReason"]
            .as_str()
            .unwrap()
            .contains("32 raw bytes")
    );

    // All-zero 32-byte scalar is rejected as an invalid secp256k1 signing key.
    let zero_key = temp.path.join("zero.key");
    std::fs::write(&zero_key, [0x00u8; 32]).unwrap();
    let zero_demo = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["demo-x402", "--db"])
        .arg(temp.path.join("zero.sqlite"))
        .arg("--sim-key-file")
        .arg(&zero_key)
        .output()
        .unwrap();
    assert!(!zero_demo.status.success());
    assert!(String::from_utf8_lossy(&zero_demo.stderr).contains("invalid signing key"));

    // Combining --usb with --sim-key-file is rejected at CLI parse time.
    let conflict_out = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["demo-x402", "--usb", "/dev/null", "--sim-key-file"])
        .arg(&key_file)
        .output()
        .unwrap();
    assert!(!conflict_out.status.success());
    assert!(String::from_utf8_lossy(&conflict_out.stderr).contains("cannot be used with"));
}

#[test]
fn x402_server_requires_issued_route_and_pinned_key_and_rejects_duplicate_headers() {
    let trusted = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
    let other = LocalSigner::from_bytes(&[0x22; 32]).unwrap();
    let server =
        spawn_mock_x402_server_with_pin("127.0.0.1:0", Some(trusted.pubkey_compressed())).unwrap();
    let (status, body) = send_http(server.addr, "/api/quote", &[]);
    assert_eq!(status, 402);
    let payment: X402PaymentRequired = serde_json::from_str(&body).unwrap();
    let intent = payment.eip3009;
    let nonce = intent.nonce;
    let now = now_ms();
    let request = ChallengeRequest {
        v: PROTOCOL_VERSION,
        challenge_id: format!("x402-{}", hex::encode(nonce)),
        nonce,
        ts_ms: now,
        expires_ms: now + 60_000,
        ttl_ms: 60_000,
        kind: ActionKind::X402Payment,
        host_claimed_tier: RiskTier::T0,
        summary_lines: vec!["Quote".into()],
        action_hash: signing_digest(&intent),
        confirm_code: None,
        eip3009: Some(intent),
    };

    let make_receipt = |signer| {
        let mut transport =
            MockTuiTransport::with_signer(default_cfg(), signer, TuiDriver::scripted(vec![], None));
        let receipt = transport.request_approval(&request).unwrap();
        assert_eq!(receipt.decision, Decision::Allow);
        serde_json::to_string(&receipt).unwrap()
    };
    let other_payment = make_receipt(other);
    let trusted_payment = make_receipt(trusted);

    assert_eq!(
        send_http(server.addr, "/api/quote", &[&other_payment]).0,
        403
    );
    assert_eq!(
        send_http(server.addr, "/api/trap", &[&trusted_payment]).0,
        403
    );
    assert_eq!(
        send_http(
            server.addr,
            "/api/quote",
            &[&trusted_payment, &trusted_payment]
        )
        .0,
        400
    );
    assert_eq!(
        send_http(server.addr, "/api/quote", &[&trusted_payment]).0,
        200
    );
    assert_eq!(
        send_http(server.addr, "/api/quote", &[&trusted_payment]).0,
        403
    );
}

#[test]
fn x402_client_rejects_wrong_protocol_version_and_resource_before_approval() {
    for (version, resource, reason) in [(2, "/api/quote", "version"), (1, "/wrong", "resource")] {
        let valid_server = spawn_mock_x402_server_with_pin("127.0.0.1:0", None).unwrap();
        let (_, payload) = send_http(valid_server.addr, "/api/quote", &[]);
        let mut payload: X402PaymentRequired = serde_json::from_str(&payload).unwrap();
        valid_server.shutdown();
        payload.x402_version = version;
        payload.resource = resource.into();
        let payload = serde_json::to_string(&payload).unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let join = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap() > 0 && line != "\r\n" {
                line.clear();
            }
            write!(stream, "HTTP/1.1 402 Payment Required\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}", payload.len())
                .unwrap();
        });

        let audit = AuditLog::open_in_memory().unwrap();
        let mut transport = MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));
        let result = execute_x402_request(addr, "/api/quote", &mut transport, &audit);
        join.join().unwrap();
        assert!(result.unwrap_err().contains(reason));
        assert_eq!(transport.policy().cumulative_spent_micro_usdc(), 0);
        assert_eq!(audit.verify_chain(None, None, None).unwrap().total_rows, 0);
    }
}

struct ReceiptTestTransport {
    mock: MockTuiTransport,
    pin: Vec<u8>,
    wrong_challenge: bool,
}

impl SignetTransport for ReceiptTestTransport {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        Some(&self.pin)
    }

    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        self.mock.ping()
    }

    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let mut req = req.clone();
        if self.wrong_challenge {
            req.challenge_id = "different-challenge".into();
        }
        let receipt = self.mock.request_approval(&req)?;
        verify_receipt(&receipt, None)?;
        Ok(receipt)
    }
}

fn bash_hook_input() -> ClaudeHookInput {
    ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git status"}),
        cwd: Some(".".into()),
        session_id: None,
    }
}

fn check_hook_cli_denial(stdin: &str, db: &str, expected_reason: &str) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["hook-claude", "--non-interactive", "--db", db])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let denied: Value = serde_json::from_slice(&output.stdout).unwrap();
    let denied = &denied["hookSpecificOutput"];
    assert_eq!(denied["hookEventName"], "PreToolUse");
    assert_eq!(denied["permissionDecision"], "deny");
    let reason = denied["permissionDecisionReason"].as_str().unwrap();
    assert!(reason.starts_with("SIGNET FAIL-CLOSED:"), "{reason}");
    assert!(reason.contains(expected_reason), "{reason}");
}

fn send_http(addr: SocketAddr, path: &str, payment_headers: &[&str]) -> (u16, String) {
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    let mut request = format!("GET {path} HTTP/1.1\r\nHost: {addr}\r\nConnection: close\r\n");
    for header in payment_headers {
        request.push_str(&format!("X-PAYMENT: {header}\r\n"));
    }
    request.push_str("\r\n");
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (head, body) = response.split_once("\r\n\r\n").unwrap();
    let status = head
        .split_ascii_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    (status, body.into())
}

struct TestDirectory {
    path: PathBuf,
}

impl TestDirectory {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "signet-test-{}-{:016x}",
            std::process::id(),
            rand::random::<u64>(),
        ));
        std::fs::create_dir(&path).unwrap();
        Self { path }
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn usb_serial_transport_fails_closed_when_unplugged_and_frames_ndjson() {
    let audit = AuditLog::open_in_memory().unwrap();
    let mut usb = UsbSerialTransport::new("/dev/ttyACM0-nonexistent");

    let input = ClaudeHookInput {
        tool_name: "Bash".into(),
        tool_input: json!({"command": "git status"}),
        cwd: Some(".".into()),
        session_id: None,
    };
    let (out, receipt) = handle_claude_pre_tool_use(&input, &mut usb, &audit).unwrap();
    assert_eq!(out.hook_specific_output.permission_decision, "deny");
    assert_eq!(receipt.decision, Decision::Timeout);
    assert!(out
        .hook_specific_output
        .permission_decision_reason
        .contains("FAIL-CLOSED"));

    // Verify NDJSON framing helper roundtrips cleanly.
    let ping = WireFrame::Ping(signet_proto::HeartbeatPing { v: 1, ts_ms: 42 });
    let encoded = UsbSerialTransport::encode_ndjson_frame(&ping).unwrap();
    assert!(encoded.ends_with(b"\n"));
    let decoded =
        UsbSerialTransport::decode_ndjson_frame(std::str::from_utf8(&encoded).unwrap()).unwrap();
    assert_eq!(decoded, ping);
    assert!(
        UsbSerialTransport::decode_ndjson_frame(r#"{"frame":"ping","v":2,"ts_ms":42}"#).is_err()
    );
    assert!(UsbSerialTransport::encode_ndjson_frame(&WireFrame::Ping(
        signet_proto::HeartbeatPing { v: 2, ts_ms: 42 }
    ))
    .is_err());
    assert!(UsbSerialTransport::decode_ndjson_frame(
        "{\n\"frame\":\"ping\",\"v\":1,\"ts_ms\":42}\n"
    )
    .is_err());
    assert!(UsbSerialTransport::decode_ndjson_frame(
        "{\r\"frame\":\"ping\",\"v\":1,\"ts_ms\":42}\n"
    )
    .is_err());
    let padded = format!(
        "{}{}",
        " ".repeat(MAX_FRAME_BYTES - encoded.len()),
        std::str::from_utf8(&encoded).unwrap()
    );
    assert!(UsbSerialTransport::decode_ndjson_frame(&padded).is_ok());
    assert!(UsbSerialTransport::decode_ndjson_frame(&format!(" {padded}")).is_err());
}

#[cfg(target_os = "linux")]
mod usb_pty {
    use super::*;
    use std::ffi::CStr;
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::mem::MaybeUninit;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::fs::{symlink, OpenOptionsExt};
    use std::sync::Mutex;
    use std::time::Instant;

    struct Pty {
        path: String,
        master: File,
        slave: File,
    }

    impl Pty {
        fn open() -> Self {
            let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
            assert_ne!(fd, -1, "posix_openpt: {}", io::Error::last_os_error());
            let master = unsafe { File::from_raw_fd(fd) };
            assert_eq!(
                unsafe { libc::grantpt(fd) },
                0,
                "grantpt: {}",
                io::Error::last_os_error()
            );
            assert_eq!(
                unsafe { libc::unlockpt(fd) },
                0,
                "unlockpt: {}",
                io::Error::last_os_error()
            );
            let path = {
                static PTSNAME_LOCK: Mutex<()> = Mutex::new(());
                // ptsname returns shared storage. Copy the path before releasing the lock.
                let _guard = PTSNAME_LOCK.lock().unwrap();
                let name = unsafe { libc::ptsname(fd) };
                assert!(!name.is_null(), "ptsname: {}", io::Error::last_os_error());
                unsafe { CStr::from_ptr(name) }.to_str().unwrap().to_owned()
            };
            // Keep the slave alive while the peer waits for the host to open its own handle.
            let slave = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOCTTY)
                .open(&path)
                .unwrap();
            Self {
                path,
                master,
                slave,
            }
        }

        fn transport(&self) -> UsbSerialTransport {
            UsbSerialTransport::new(&self.path)
        }

        fn start_peer<T: Send + 'static>(
            &self,
            run: impl FnOnce(&mut Peer) -> T + Send + 'static,
        ) -> thread::JoinHandle<T> {
            // The test keeps its master handle open until the host receives the response.
            let master = self.master.try_clone().unwrap();
            thread::spawn(move || run(&mut Peer(BufReader::new(master))))
        }
    }

    struct Peer(BufReader<File>);

    impl Peer {
        fn receive(&mut self) -> WireFrame {
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut line = Vec::new();
            while line.len() < MAX_FRAME_BYTES {
                if self.0.buffer().is_empty() {
                    let mut descriptor = libc::pollfd {
                        fd: self.0.get_ref().as_raw_fd(),
                        events: libc::POLLIN,
                        revents: 0,
                    };
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    let ready = unsafe {
                        libc::poll(&mut descriptor, 1, remaining.as_millis() as libc::c_int)
                    };
                    assert_eq!(ready, 1, "mock Dabao did not receive a complete host frame");
                    assert_ne!(
                        descriptor.revents & libc::POLLIN,
                        0,
                        "mock Dabao PTY closed"
                    );
                }
                let mut byte = [0];
                self.0.read_exact(&mut byte).unwrap();
                line.push(byte[0]);
                if byte[0] == b'\n' {
                    return UsbSerialTransport::decode_ndjson_frame(
                        std::str::from_utf8(&line).unwrap(),
                    )
                    .unwrap();
                }
            }
            panic!("mock Dabao received an oversized host frame");
        }

        fn receive_ping(&mut self) {
            let WireFrame::Ping(ping) = self.receive() else {
                panic!("mock Dabao expected Ping");
            };
            assert_eq!(ping.v, PROTOCOL_VERSION);
            assert!(ping.ts_ms > 0);
        }

        fn receive_challenge(&mut self) -> ChallengeRequest {
            let WireFrame::Challenge(request) = self.receive() else {
                panic!("mock Dabao expected Challenge after Pong");
            };
            request
        }

        fn send(&mut self, frame: WireFrame) {
            self.write(&UsbSerialTransport::encode_ndjson_frame(&frame).unwrap());
        }

        fn write(&mut self, bytes: &[u8]) {
            self.0.get_mut().write_all(bytes).unwrap();
        }

        fn approve(&mut self, device: &mut MockTuiTransport) {
            self.receive_ping();
            self.send(WireFrame::Pong(device.ping().unwrap()));
            let request = self.receive_challenge();
            self.send(WireFrame::Receipt(
                device.request_approval(&request).unwrap(),
            ));
        }
    }

    fn pong() -> HeartbeatPong {
        HeartbeatPong {
            v: PROTOCOL_VERSION,
            armed: true,
            cumulative_spent_micro_usdc: 50_123,
            device_ts_ms: 42,
        }
    }

    fn terminal_settings(file: &File) -> libc::termios {
        let mut settings = MaybeUninit::uninit();
        assert_eq!(
            unsafe { libc::tcgetattr(file.as_raw_fd(), settings.as_mut_ptr()) },
            0
        );
        unsafe { settings.assume_init() }
    }

    #[test]
    fn ping_drains_stale_input_and_returns_exact_pong() {
        let mut pty = Pty::open();
        let mut settings = terminal_settings(&pty.slave);
        settings.c_lflag &= !libc::ECHO;
        let fd = pty.slave.as_raw_fd();
        assert_eq!(unsafe { libc::tcsetattr(fd, libc::TCSANOW, &settings) }, 0);
        let mut stale = pong();
        stale.device_ts_ms = 1;
        let stale = UsbSerialTransport::encode_ndjson_frame(&WireFrame::Pong(stale)).unwrap();
        pty.master.write_all(&stale).unwrap();
        let mut descriptor = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut descriptor, 1, 1000) }, 1);
        assert_ne!(descriptor.revents & libc::POLLIN, 0);

        let peer = pty.start_peer(|peer| {
            peer.receive_ping();
            let reply = UsbSerialTransport::encode_ndjson_frame(&WireFrame::Pong(pong())).unwrap();
            peer.write(&vec![b' '; MAX_FRAME_BYTES - reply.len()]);
            peer.write(&reply);
        });
        assert_eq!(pty.transport().ping().unwrap(), pong());
        peer.join().unwrap();

        let settings = terminal_settings(&pty.slave);
        assert_eq!(settings.c_lflag & (libc::ICANON | libc::ECHO), 0);
        assert_eq!(
            settings.c_cflag & (libc::CSIZE | libc::PARENB | libc::CSTOPB),
            libc::CS8
        );
        assert_eq!(unsafe { libc::cfgetispeed(&settings) }, libc::B115200);
        assert_eq!(unsafe { libc::cfgetospeed(&settings) }, libc::B115200);
    }

    #[test]
    fn claude_and_x402_verify_pinned_pty_receipts_and_audit_chain() {
        let pty = Pty::open();
        let signer = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
        let pin = signer.pubkey_compressed();
        let peer = pty.start_peer(move |peer| {
            let mut device = MockTuiTransport::with_signer(
                default_cfg(),
                signer,
                TuiDriver::scripted(vec![], None),
            );
            for _ in 0..3 {
                peer.approve(&mut device);
            }
        });
        let mut transport = pty.transport().with_expected_pubkey(pin.clone());
        let audit = AuditLog::open_in_memory().unwrap();

        let (output, receipt) =
            handle_claude_pre_tool_use(&bash_hook_input(), &mut transport, &audit).unwrap();
        assert_eq!(output.hook_specific_output.permission_decision, "allow");
        assert_eq!(receipt.effective_tier, RiskTier::T0);
        verify_receipt(&receipt, Some(&pin)).unwrap();

        let server = spawn_mock_x402_server_with_pin("127.0.0.1:0", Some(pin.clone())).unwrap();
        let quote =
            execute_x402_request(server.addr, "/api/quote", &mut transport, &audit).unwrap();
        assert_eq!(quote.status_code, 200);
        assert_eq!(quote.receipt.effective_tier, RiskTier::T0);
        assert_eq!(quote.receipt.cumulative_spent_micro_usdc, 50_000);
        let signature = quote.receipt.eip3009_signature.as_deref().unwrap();
        assert_eq!(signature.len(), 65);
        verify_eip3009_signature(&quote.receipt.signed_digest, signature, &pin).unwrap();

        let wrong_pin = LocalSigner::from_bytes(&[0x22; 32])
            .unwrap()
            .pubkey_compressed();
        let mut transport = transport.with_expected_pubkey(wrong_pin);
        let error =
            handle_claude_pre_tool_use(&bash_hook_input(), &mut transport, &audit).unwrap_err();
        assert!(error.contains("pinned public key"), "{error}");
        peer.join().unwrap();
        assert_eq!(
            audit
                .verify_chain(Some(&pin), None, Some(2))
                .unwrap()
                .total_rows,
            2
        );
    }

    #[test]
    fn disarmed_heartbeat_preserves_the_open_link_for_the_vault_receipt() {
        let pty = Pty::open();
        let temp = TestDirectory::new();
        let alias = temp.path.join("dabao");
        symlink(&pty.path, &alias).unwrap();
        let mut transport = UsbSerialTransport::new(alias.to_str().unwrap());
        let peer = pty.start_peer(move |peer| {
            peer.receive_ping();
            // A second open by the host would fail after the alias disappears.
            std::fs::remove_file(alias).unwrap();
            let mut device =
                MockTuiTransport::new(default_cfg(), TuiDriver::scripted(vec![], None));
            device.policy_mut().set_armed(false);
            peer.send(WireFrame::Pong(device.ping().unwrap()));
            let request = peer.receive_challenge();
            let mut receipt = device.request_approval(&request).unwrap();
            receipt.signature.clear();
            peer.send(WireFrame::Receipt(receipt.clone()));
            receipt
        });
        let request = build_claude_challenge(&bash_hook_input()).unwrap();
        let receipt = transport.request_approval(&request).unwrap();
        assert_eq!(receipt.decision, Decision::KillSwitch);
        assert_eq!(receipt, peer.join().unwrap());
    }

    #[test]
    fn silent_peer_times_out_before_sending_a_challenge() {
        let pty = Pty::open();
        let peer = pty.start_peer(Peer::receive_ping);
        let mut transport = pty.transport().with_timeout_ms(250);
        let request = build_claude_challenge(&bash_hook_input()).unwrap();
        let start = Instant::now();
        let error = transport.request_approval(&request).unwrap_err();
        let elapsed = start.elapsed();
        assert!(error.starts_with("FAIL-CLOSED:"), "{error}");
        assert!(
            error.contains("heartbeat failed: read failed: serial timeout"),
            "{error}"
        );
        assert!(elapsed >= Duration::from_millis(250), "{elapsed:?}");
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        peer.join().unwrap();
        let mut descriptor = libc::pollfd {
            fd: pty.master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut descriptor, 1, 0) }, 0);
    }

    #[test]
    fn silent_approval_uses_the_challenge_ttl_after_the_heartbeat() {
        let pty = Pty::open();
        let peer = pty.start_peer(|peer| {
            peer.receive_ping();
            peer.send(WireFrame::Pong(pong()));
            peer.receive_challenge()
        });
        let mut transport = pty.transport().with_timeout_ms(250);
        let mut request = build_claude_challenge(&bash_hook_input()).unwrap();
        request.ttl_ms = 400;
        request.expires_ms = request.ts_ms + request.ttl_ms;
        let start = Instant::now();
        let error = transport.request_approval(&request).unwrap_err();
        let elapsed = start.elapsed();
        assert!(error.starts_with("FAIL-CLOSED:"), "{error}");
        assert!(error.ends_with("read failed: serial timeout"), "{error}");
        assert!(
            elapsed >= Duration::from_millis(request.ttl_ms),
            "{elapsed:?}"
        );
        assert!(elapsed < Duration::from_secs(2), "{elapsed:?}");
        assert_eq!(request, peer.join().unwrap());
    }

    #[test]
    fn rejects_bad_pty_frames() {
        let oversized = vec![b' '; MAX_FRAME_BYTES + 1];
        for (frame, reason) in [
            (oversized.as_slice(), "exceeds MAX_FRAME_BYTES"),
            (b"{invalid}\n", "decode error"),
            (b"\xff\n", "invalid frame UTF-8"),
            (b"{\"frame\":\"ping\",\"v\":1,\"ts_ms\":42}\n", "expected a Pong"),
            (b"{\"frame\":\"pong\",\"v\":2,\"armed\":true,\"cumulative_spent_micro_usdc\":0,\"device_ts_ms\":0}\n", "unsupported frame protocol version 2"),
        ] {
            let pty = Pty::open();
            let frame = frame.to_vec();
            let peer = pty.start_peer(move |peer| {
                peer.receive_ping();
                peer.write(&frame);
            });
            let error = pty.transport().ping().unwrap_err();
            assert!(error.starts_with("FAIL-CLOSED:"), "{error}");
            assert!(error.contains(reason), "{error}");
            peer.join().unwrap();
        }
    }

    #[test]
    fn ping_fails_closed_on_peer_hangup() {
        let Pty {
            path,
            master,
            slave: _slave,
        } = Pty::open();
        let peer = thread::spawn(move || Peer(BufReader::new(master)).receive_ping());
        let error = UsbSerialTransport::new(path).ping().unwrap_err();
        assert!(error.starts_with("FAIL-CLOSED:"), "{error}");
        assert!(error.contains("serial hangup"), "{error}");
        peer.join().unwrap();
    }

    #[test]
    fn ping_cli_reports_live_status_and_fail_closed_exit() {
        let pty = Pty::open();
        let peer = pty.start_peer(|peer| {
            peer.receive_ping();
            peer.send(WireFrame::Pong(pong()));
        });
        let ping = |path: &str| {
            Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
                .args(["ping", "--usb", path, "--timeout-ms", "1000"])
                .output()
                .unwrap()
        };
        let live = ping(&pty.path);
        assert!(live.status.success());
        assert_eq!(
            String::from_utf8(live.stdout).unwrap(),
            "OK: Dabao alive | armed=true | spent=$0.050123 | device_ts_ms=42\n"
        );
        peer.join().unwrap();

        let temp = TestDirectory::new();
        let offline = ping(temp.path.join("missing").to_str().unwrap());
        assert_eq!(offline.status.code(), Some(1));
        assert!(String::from_utf8(offline.stderr)
            .unwrap()
            .contains("FAIL-CLOSED:"));
    }

    #[test]
    fn doctor_survives_25_fresh_opens_under_duplex_framebuffer_flood() {
        let pty = Pty::open();
        let mut settings = terminal_settings(&pty.slave);
        unsafe { libc::cfmakeraw(&mut settings) };
        assert_eq!(
            unsafe { libc::tcsetattr(pty.slave.as_raw_fd(), libc::TCSANOW, &settings) },
            0
        );
        // A separate writer injects reverse traffic. Doctor itself must only
        // transmit a Ping. The peer sends whole lines, never inserting a Pong
        // in the middle of a framebuffer.
        let mut reverse = pty.slave.try_clone().unwrap();
        let peer = pty.start_peer(move |peer| {
            let frame = json!({
                "frame": "ui_tick", "v": 1, "state": "idle", "armed": true,
                "scroll_idx": 0, "scroll_total": 0, "anim_frame": 0,
                "oled_frame": "ac".repeat(1024)
            });
            let tick = format!("{frame}\n");
            let mut replies = 0;
            let mut ticks = 0;
            while replies < 25 {
                peer.write(tick.as_bytes());
                reverse.write_all(tick.as_bytes()).unwrap();
                loop {
                    match peer.receive() {
                        WireFrame::UiTick(frame) => {
                            assert_eq!(frame.oled_frame.unwrap().len(), 2048);
                            ticks += 1;
                            break;
                        }
                        WireFrame::Ping(ping) => {
                            assert_eq!(ping.v, PROTOCOL_VERSION);
                            replies += 1;
                            for _ in 0..4 {
                                peer.write(tick.as_bytes());
                            }
                            let mut status = pong();
                            status.device_ts_ms = replies;
                            peer.send(WireFrame::Pong(status));
                        }
                        _ => panic!("unexpected host request"),
                    }
                }
            }
            assert!(ticks >= 25);
        });
        for cycle in 1..=25 {
            let output = doctor(&pty.path);
            assert!(output.status.success(), "cycle {cycle}: {output:?}");
            let stdout = String::from_utf8(output.stdout).unwrap();
            assert!(
                stdout
                    .trim_end()
                    .ends_with(&format!("device_ts_ms={cycle}")),
                "{stdout}"
            );
        }
        peer.join().unwrap();
    }

    #[test]
    fn doctor_cli_reports_armed_budget_without_requesting_approval() {
        let pty = Pty::open();
        let peer = pty.start_peer(|peer| {
            peer.receive_ping();
            let mut status = pong();
            status.cumulative_spent_micro_usdc = 50_000;
            peer.send(WireFrame::Pong(status));
        });
        let output = doctor(&pty.path);
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let stdout = String::from_utf8(output.stdout).unwrap();
        for expected in [
            "non-sysfs/PTY",
            "armed=true",
            "spent=$0.050000 (50000 micro-USDC)",
            "owc_ticks_used=5/500",
            "remaining $0.05 T0 runs=99",
            "device_ts_ms=42",
        ] {
            assert!(stdout.contains(expected), "{stdout}");
        }
        assert!(output.stderr.is_empty(), "{:?}", output.stderr);
        peer.join().unwrap();
        let mut descriptor = libc::pollfd {
            fd: pty.master.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(
            unsafe { libc::poll(&mut descriptor, 1, 0) },
            0,
            "doctor must only send Ping"
        );
    }

    fn doctor(path: &str) -> std::process::Output {
        Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
            .args(["doctor", "--usb", path, "--timeout-ms", "250"])
            .output()
            .unwrap()
    }

    #[test]
    fn doctor_cli_fails_when_disarmed() {
        let pty = Pty::open();
        let peer = pty.start_peer(|peer| {
            peer.receive_ping();
            let mut status = pong();
            status.armed = false;
            peer.send(WireFrame::Pong(status));
        });
        let output = doctor(&pty.path);
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8(output.stdout)
            .unwrap()
            .contains("armed=false"));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("red PC8 toggle open"), "{stderr}");
        peer.join().unwrap();
    }

    #[test]
    fn doctor_cli_fails_on_missing_path_or_silent_peer() {
        let temp = TestDirectory::new();
        let output = doctor(temp.path.join("missing").to_str().unwrap());
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8(output.stderr).unwrap();
        for expected in ["reading/writing", "cable", "dialout"] {
            assert!(stderr.contains(expected), "{stderr}");
        }

        let pty = Pty::open();
        let peer = pty.start_peer(Peer::receive_ping);
        let output = doctor(&pty.path);
        assert_eq!(output.status.code(), Some(1));
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(stderr.contains("FAIL-CLOSED:"), "{stderr}");
        assert!(stderr.contains("serial timeout"), "{stderr}");
        peer.join().unwrap();
    }

    #[test]
    fn doctor_cli_warns_at_three_remaining_runs_and_saturates_over_cap() {
        for (spent, expected_ticks, remaining, expect_warn) in [
            (1, 1, 99, false),
            (50_001, 6, 98, false),
            (1_000_000, 100, 80, false),
            (4_800_000, 480, 4, false),
            (4_850_000, 485, 3, true),
            (4_950_001, 496, 0, true),
            (5_010_000, 501, 0, true),
            (u64::MAX, u64::MAX.div_ceil(10_000), 0, true),
        ] {
            let pty = Pty::open();
            let peer = pty.start_peer(move |peer| {
                peer.receive_ping();
                let mut status = pong();
                status.cumulative_spent_micro_usdc = spent;
                peer.send(WireFrame::Pong(status));
            });
            let output = doctor(&pty.path);
            assert_eq!(output.status.code(), Some(0), "{output:?}");
            let stdout = String::from_utf8(output.stdout).unwrap();
            assert!(
                stdout.contains(&format!("owc_ticks_used={expected_ticks}/500")),
                "{stdout}"
            );
            assert!(
                stdout.contains(&format!("remaining $0.05 T0 runs={remaining}")),
                "{stdout}"
            );
            let stderr = String::from_utf8(output.stderr).unwrap();
            if expect_warn {
                assert!(
                    stderr.contains(&format!("WARNING: only {remaining}")),
                    "{stderr}"
                );
            } else {
                assert!(!stderr.contains("WARNING:"), "{stderr}");
            }
            peer.join().unwrap();
        }
    }

    #[test]
    fn demo_x402_cli_uses_pty_and_writes_signed_audit_rows() {
        let pty = Pty::open();
        let signer = LocalSigner::from_bytes(&[0x11; 32]).unwrap();
        let pin = signer.pubkey_compressed();
        let peer = pty.start_peer(move |peer| {
            let mut device = MockTuiTransport::with_signer(
                default_cfg(),
                signer,
                TuiDriver::scripted(vec![FrictionInput::PressDeny], None),
            );
            peer.approve(&mut device);
            peer.approve(&mut device);
        });
        let temp = TestDirectory::new();
        let db = temp.path.join("audit.sqlite");
        let output = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
            .args([
                "demo-x402",
                "--usb",
                &pty.path,
                "--expected-pubkey",
                &hex::encode(&pin),
                "--db",
            ])
            .arg(&db)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            stdout.contains("HTTP 200 | effective_tier=T0 | decision=ALLOW"),
            "{stdout}"
        );
        assert!(
            stdout.contains("HTTP 402 | effective_tier=T3 | decision=DENY"),
            "{stdout}"
        );
        peer.join().unwrap();
        let audit = AuditLog::open(&db).unwrap();
        assert_eq!(
            audit
                .verify_chain(Some(&pin), None, Some(2))
                .unwrap()
                .total_rows,
            2
        );
    }
}
