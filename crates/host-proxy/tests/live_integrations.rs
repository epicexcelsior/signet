use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::SigningKey;
use host_proxy::{
    audit::AuditLog,
    crypto::LocalSigner,
    gh_issue_gate::{request_and_execute_gh_issue_with, GhIssueAction, GhIssueEffect},
    git_gate::github_commit_url,
    live_env::{https_request, redact_secrets, LiveConfig, DEFAULT_SOLANA_RPC},
    playground,
    solana_gate::{self, SolanaTransfer},
    transport::{now_ms, SignetTransport},
    webhook_gate::{
        format_webhook_payload, request_and_execute_webhook_with, WebhookDelivery, WebhookMessage,
    },
};
use serde_json::{json, Value};
use signet_proto::{
    canonical_receipt_digest, keccak256, ChallengeRequest, Decision, HeartbeatPong, RiskTier,
    SignedReceipt, WireFrame, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};
use std::{
    fs,
    os::unix::fs::{symlink, DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

const PAT: &str = "fake_test_pat";
const WEBHOOK_TOKEN: &str = "fake-webhook-test-token";
const RPC_KEY: &str = "fake-rpc-test-key";

struct Scratch(PathBuf);

impl Scratch {
    fn new(parent: &Path) -> Self {
        let path = parent.join(format!("signet-live-test-{:032x}", rand::random::<u128>()));
        fs::DirBuilder::new().mode(0o700).create(&path).unwrap();
        Self(path)
    }

    fn private_file(&self, name: &str, data: impl AsRef<[u8]>) -> PathBuf {
        let path = self.0.join(name);
        playground::write_secret(&path, data.as_ref()).unwrap();
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pubkey(seed: u8) -> String {
    bs58::encode(
        SigningKey::from_bytes(&[seed; 32])
            .verifying_key()
            .as_bytes(),
    )
    .into_string()
}

#[test]
fn live_config_is_private_validated_and_redacted() {
    let fixture = Scratch::new(Path::new("/tmp"));
    let keypair = fixture.private_file("signer.json", "unread test key");
    let webhook = format!("https://discord.com/api/webhooks/123456789/{WEBHOOK_TOKEN}");
    let rpc = format!("https://devnet.example.com/?api-key={RPC_KEY}");
    let recipient = pubkey(4);
    let source = format!(
        "# comment\n\nSIGNET_GH_REPO='example/ship-it'\nSIGNET_GH_PAT=\"{PAT}\"\nSIGNET_WEBHOOK_URL={webhook}\nSIGNET_SOLANA_KEYPAIR={}\nSIGNET_SOLANA_RPC={rpc}\nSIGNET_SOLANA_RECIPIENT={recipient}\n",
        keypair.display()
    );
    let path = fixture.private_file("live.env", source);
    let alias = fixture.0.join("alias.env");
    symlink(&path, &alias).unwrap();
    assert!(LiveConfig::load(&alias).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let error = LiveConfig::load(&path).unwrap_err();
    assert!(error.contains("chmod 600"));
    assert!(error.contains(path.to_str().unwrap()));
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let config = LiveConfig::load(&path).unwrap();
    assert_eq!(config.gh_repo.as_deref(), Some("example/ship-it"));
    assert_eq!(config.gh_pat.as_deref(), Some(PAT));
    assert_eq!(config.webhook_url.as_deref(), Some(webhook.as_str()));
    assert_eq!(config.solana_keypair.as_ref(), Some(&keypair));
    assert_eq!(config.solana_rpc, rpc);
    assert_eq!(config.solana_recipient.as_deref(), Some(recipient.as_str()));
    let basic = STANDARD.encode(format!("x-access-token:{PAT}"));
    let text = format!("{PAT} {basic} {webhook} {WEBHOOK_TOKEN} {rpc} {RPC_KEY}");
    let redacted = redact_secrets(&text, &config);
    assert_eq!(redacted, "[REDACTED] ".repeat(6).trim_end());
    let debug = format!("{config:?}");
    for secret in [PAT, &basic, &webhook, WEBHOOK_TOKEN, &rpc, RPC_KEY] {
        assert!(!debug.contains(secret));
    }
    let defaults = fixture.private_file("default.env", "# no connectors enabled\n");
    assert_eq!(
        LiveConfig::load(&defaults).unwrap().solana_rpc,
        DEFAULT_SOLANA_RPC
    );
}

#[test]
fn live_config_rejects_malformed_credentials_without_echoing_them() {
    let fixture = Scratch::new(Path::new("/tmp"));
    let path = fixture.private_file("live.env", "");
    for setting in [
        "SIGNET_GH_REPO=owner/../repo",
        "SIGNET_GH_REPO=-owner/repo",
        "SIGNET_GH_REPO=owner/bad repo",
        "SIGNET_GH_PAT=\"\"",
        "SIGNET_GH_PAT=\"fake\tsecret\"",
        "SIGNET_WEBHOOK_URL=http://example.com/fake-secret",
        "SIGNET_SOLANA_RPC=\"https://devnet.example.com/key\u{7f}\"",
        "SIGNET_SOLANA_RECIPIENT=not-base58",
        "SIGNET_SOLANA_KEYPAIR=relative-key.json",
    ] {
        fs::write(&path, setting).unwrap();
        let error = LiveConfig::load(&path).unwrap_err();
        assert!(!error.contains("fake-secret"));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn real_bwrap_hides_default_and_explicit_configuration_and_live_environment() {
    let fixture = Scratch::new(Path::new("/tmp"));
    let actual_home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let home = Scratch::new(&actual_home);
    let outside_home = Scratch::new(&actual_home);
    fs::create_dir(home.0.join(".config")).unwrap();
    let keypair = home.private_file(".config/signer.json", "unread synthetic key");
    let default = home.private_file(".config/signet-live.env", format!(
        "SIGNET_GH_PAT={PAT}\nSIGNET_WEBHOOK_URL=https://hooks.slack.com/{WEBHOOK_TOKEN}\nSIGNET_SOLANA_KEYPAIR=~/.config/signer.json\nSIGNET_SOLANA_RPC=https://devnet.example.com/?api-key={RPC_KEY}\n"
    ));
    let outside_key = outside_home.private_file("signer.json", "unread synthetic key");
    let explicit = outside_home.private_file(
        "live.env",
        format!(
            "SIGNET_SOLANA_KEYPAIR={}\nSIGNET_GH_REPO=example/release\nSIGNET_GH_PAT={PAT}\n",
            outside_key.display()
        ),
    );
    let playground = fixture.0.join("playground");
    let launch = |flags: &[&str], script: &str| {
        Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
            .args(["sandbox", "--sim", "--non-interactive", "--playground"])
            .arg(&playground)
            .args(flags)
            .args(["--", "/bin/sh", "-ec", script, "sandbox-test"])
            .arg(&explicit)
            .arg(&outside_key)
            .env("HOME", &home.0)
            .env("SIGNET_GH_PAT", PAT)
            .env(
                "SIGNET_WEBHOOK_URL",
                format!("https://hooks.slack.com/{WEBHOOK_TOKEN}"),
            )
            .env("SIGNET_SOLANA_KEYPAIR", &keypair)
            .env(
                "SIGNET_SOLANA_RPC",
                format!("https://devnet.example.com/?api-key={RPC_KEY}"),
            )
            .output()
            .unwrap()
    };
    let check = r#"
        test "$SIGNET_SANDBOX" = 1
        test ! -e "$HOME/.config/signet-live.env"
        test ! -e "$HOME/.config/signer.json"
        test ! -s /workspace/.env
        test -z "${SIGNET_GH_PAT+x}"
        test -z "${SIGNET_WEBHOOK_URL+x}"
        test -z "${SIGNET_SOLANA_KEYPAIR+x}"
        test -z "${SIGNET_SOLANA_RPC+x}"
        if signet-proxy gateway-call webhook-send --channel releases --message 'gate test' 2>/tmp/denial; then
            exit 1
        fi
        grep -F 'decision DENY' /tmp/denial
    "#;
    let output = launch(&["--live", "--reset"], check);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let output = launch(
        &["--live-env", explicit.to_str().unwrap()],
        r#"
        test -c "$1" && test -c "$2"
        test -z "$(cat "$1")" && test -z "$(cat "$2")"
        if signet-proxy gateway-call gh-issue-comment --issue 7 --body 'gate test' 2>/tmp/denial; then
            exit 1
        fi
        grep -F 'decision DENY' /tmp/denial
    "#,
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(fs::read_to_string(default).unwrap().contains(PAT));
    assert!(fs::read_to_string(explicit).unwrap().contains(PAT));
}

struct Device {
    signer: LocalSigner,
    pin: Vec<u8>,
    decision: Decision,
}

impl Device {
    fn new(decision: Decision) -> Self {
        let signer = LocalSigner::generate();
        let pin = signer.pubkey_compressed();
        Self {
            signer,
            pin,
            decision,
        }
    }
}

impl SignetTransport for Device {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        Some(&self.pin)
    }

    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        unreachable!("these tests request an approval directly")
    }

    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let mut receipt = SignedReceipt {
            v: PROTOCOL_VERSION,
            challenge_id: req.challenge_id.clone(),
            effective_tier: req.host_claimed_tier,
            decision: self.decision,
            request_voice_steer: false,
            voice_steer_note: None,
            signed_digest: req.action_hash,
            signature: vec![],
            eip3009_signature: None,
            signer_pubkey: self.pin.clone(),
            policy_epoch: 1,
            cumulative_spent_micro_usdc: 0,
            device_ts_ms: now_ms(),
        };
        if self.decision != Decision::KillSwitch {
            receipt.signature = self.signer.sign_prehash(&canonical_receipt_digest(
                receipt.v,
                &receipt.challenge_id,
                receipt.effective_tier,
                receipt.decision,
                false,
                None,
                &receipt.signed_digest,
                None,
                1,
                0,
                receipt.device_ts_ms,
            ))?;
        }
        Ok(receipt)
    }
}

#[test]
fn github_issue_comment_callback_requires_pinned_allow_and_returns_comment_url() {
    let repo = "example/release";
    let comment = "Check passed";
    let url = "https://github.com/example/release/issues/7#issuecomment-99";
    for decision in [Decision::Deny, Decision::KillSwitch, Decision::Allow] {
        let action = GhIssueAction::new(repo, 7, Some(comment), false).unwrap();
        assert_eq!(action.challenge().host_claimed_tier, RiskTier::T2);
        let canonical = json!(["SIGNET_GH_ISSUE_V1", repo, 7, comment, false]).to_string();
        assert_eq!(
            action.challenge().action_hash,
            keccak256(canonical.as_bytes())
        );
        assert_eq!(
            action.challenge().summary_lines,
            [
                "GH ISSUE #7 COMMENT",
                "repo: example/release",
                "msg: Check passed"
            ]
        );
        let audit = AuditLog::open_in_memory().unwrap();
        let mut device = Device::new(decision);
        let mut calls = 0;
        let result = request_and_execute_gh_issue_with(&action, &mut device, &audit, |action| {
            calls += 1;
            assert_eq!(action.comment(), Some(comment));
            Ok(GhIssueEffect {
                comment_url: Some(url.into()),
                closed: false,
            })
        });
        if decision == Decision::Allow {
            assert_eq!(calls, 1);
            assert_eq!(result.unwrap().comment_url.as_deref(), Some(url));
        } else {
            assert_eq!(calls, 0);
            assert!(result.is_err());
        }
    }
    let close = GhIssueAction::new(repo, 7, None, true).unwrap();
    assert_eq!(close.challenge().host_claimed_tier, RiskTier::T3);
    assert_eq!(close.challenge().summary_lines[0], "GH ISSUE #7 CLOSE");
    assert!(GhIssueAction::new(repo, 0, Some(comment), false).is_err());
    assert!(GhIssueAction::new(repo, 7, Some(&"é".repeat(2001)), false).is_err());
    assert!(GhIssueAction::new(repo, 7, None, false).is_err());
}

#[test]
fn webhook_callback_requires_pinned_allow_and_receives_reviewed_text() {
    for decision in [Decision::Deny, Decision::KillSwitch, Decision::Allow] {
        let action = WebhookMessage::new("#releases", " Check passed ").unwrap();
        let canonical = json!(["SIGNET_WEBHOOK_V1", "#releases", "Check passed"]).to_string();
        assert_eq!(
            action.challenge().action_hash,
            keccak256(canonical.as_bytes())
        );
        assert_eq!(action.challenge().host_claimed_tier, RiskTier::T2);
        assert_eq!(
            action.challenge().summary_lines,
            ["SEND WEBHOOK", "ch: #releases", "msg: Check passed"]
        );
        let mut device = Device::new(decision);
        let audit = AuditLog::open_in_memory().unwrap();
        let mut calls = 0;
        let result = request_and_execute_webhook_with(&action, &mut device, &audit, |action| {
            calls += 1;
            assert_eq!(
                format!("ch: {}", action.channel()),
                action.challenge().summary_lines[1]
            );
            assert_eq!(
                format!("msg: {}", action.message()),
                action.challenge().summary_lines[2]
            );
            Ok(WebhookDelivery {
                target_host: "hooks.slack.com".into(),
                http_status: 200,
            })
        });
        if decision == Decision::Allow {
            assert_eq!(calls, 1);
            let result = result.unwrap();
            assert!(result.delivered);
            assert_eq!(result.message, "Check passed");
        } else {
            assert_eq!(calls, 0);
            assert!(result.is_err());
        }
    }
    assert!(WebhookMessage::new("bad/channel", "hello").is_err());
    assert!(WebhookMessage::new("channel", "  ").is_err());
    assert!(WebhookMessage::new("channel", &"é".repeat(513)).is_err());
    let message = format!("A{}Z", "\u{1b}".repeat(510));
    let action = WebhookMessage::new(&"a".repeat(64), &message).unwrap();
    let wire = serde_json::to_vec(&WireFrame::Challenge(action.challenge().clone())).unwrap();
    assert!(wire.len() < MAX_FRAME_BYTES);
    assert_eq!(
        action.challenge().summary_lines[4..].concat(),
        format!("msg: {message}")
    );
}

#[test]
fn webhook_payload_matches_provider_and_host() {
    let action = WebhookMessage::new("#releases", "Ship \"safe\"").unwrap();
    for (url, expected) in [
        (
            "https://discord.com/api/webhooks/id/token",
            json!({"content":"[#releases] Ship \"safe\""}),
        ),
        (
            "https://discordapp.com/api/webhooks/id/token",
            json!({"content":"[#releases] Ship \"safe\""}),
        ),
        (
            "https://hooks.slack.com/services/id/token",
            json!({"text":"[#releases] Ship \"safe\""}),
        ),
        (
            "https://hooks.slack.com.example.com/path",
            json!({"channel":"#releases","message":"Ship \"safe\"","source":"signet"}),
        ),
        (
            "https://discord.com/another/path",
            json!({"channel":"#releases","message":"Ship \"safe\"","source":"signet"}),
        ),
    ] {
        let payload = format_webhook_payload(url, &action).unwrap();
        assert_eq!(payload.content_type, "application/json");
        assert_eq!(payload.title, None);
        assert_eq!(
            serde_json::from_str::<Value>(&payload.body).unwrap(),
            expected
        );
    }
    let payload = format_webhook_payload("https://ntfy.sh/topic", &action).unwrap();
    assert_eq!(payload.content_type, "text/plain; charset=utf-8");
    assert_eq!(payload.title.as_deref(), Some("Signet [#releases]"));
    assert_eq!(payload.body, "Ship \"safe\"");
    assert!(format_webhook_payload("https://hooks.slack.com@elsewhere.com/path", &action).is_err());
}

#[test]
fn git_commit_links_are_canonical_github_https_urls() {
    let sha = "0123456789abcdef0123456789abcdef01234567";
    let url = format!("https://github.com/owner/repo/commit/{sha}");
    assert_eq!(
        github_commit_url("https://github.com/owner/repo.git", sha).as_deref(),
        Some(url.as_str())
    );
    assert_eq!(
        github_commit_url("https://github.com/owner/repo", sha).as_deref(),
        Some(url.as_str())
    );
    for remote in [
        "https://github.com.example.com/owner/repo",
        "https://github.com/owner/../repo",
        "git@github.com:owner/repo",
        "/tmp/local.git",
        "https://github.com/owner/repo/extra",
    ] {
        assert_eq!(github_commit_url(remote, sha), None);
    }
    assert_eq!(
        github_commit_url("https://github.com/owner/repo", "bad"),
        None
    );
}

#[test]
fn solana_checks_host_keypair_and_reads_only_the_public_sidecar() {
    let fixture = Scratch::new(Path::new(&std::env::var_os("HOME").unwrap()));
    let keypair = fixture.private_file("signer.json", "unread invalid JSON");
    let sender = fixture.private_file("signer.pub", pubkey(9));
    assert!(solana_gate::validate_host_keypair_file(&keypair).is_ok());
    assert_eq!(
        solana_gate::read_keypair_sender(&keypair).unwrap(),
        solana_gate::read_sender_any(&sender).unwrap()
    );
    fs::set_permissions(&keypair, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(solana_gate::validate_host_keypair_file(&keypair).is_err());
    fs::set_permissions(&keypair, fs::Permissions::from_mode(0o600)).unwrap();
    let alias = fixture.0.join("alias.json");
    symlink(&keypair, &alias).unwrap();
    assert!(solana_gate::validate_host_keypair_file(&alias).is_err());
    let descendant = fixture.0.join("linked-parent");
    symlink(&fixture.0, &descendant).unwrap();
    assert!(solana_gate::validate_host_keypair_file(&descendant.join("signer.json")).is_err());
    assert!(solana_gate::validate_host_keypair_file(&fixture.0.join("../signer.json")).is_err());
    fs::remove_file(&sender).unwrap();
    assert!(solana_gate::read_keypair_sender(&keypair)
        .unwrap_err()
        .contains("--sender"));
    fs::hard_link(&keypair, &sender).unwrap();
    assert!(solana_gate::read_keypair_sender(&keypair)
        .unwrap_err()
        .contains("aliases"));
}

#[test]
fn solana_serializes_confirmation_fields_only_when_present() {
    let fixture = Scratch::new(Path::new("/tmp"));
    let signer = SigningKey::from_bytes(&[7; 32]);
    let keypair = fixture.private_file(
        "signer.json",
        serde_json::to_vec(signer.to_keypair_bytes().as_slice()).unwrap(),
    );
    let action = SolanaTransfer::new(
        "SOL",
        "0.01",
        &pubkey(8),
        "devnet",
        signer.verifying_key().to_bytes(),
        None,
    )
    .unwrap();
    let audit = AuditLog::open_in_memory().unwrap();
    let mut device = Device::new(Decision::Allow);
    let mut submission = solana_gate::request_and_execute_solana_with_submission(
        &action,
        &keypair,
        &mut device,
        &audit,
        false,
        |_, _| unreachable!(),
    )
    .unwrap();
    let offline = serde_json::to_value(&submission).unwrap();
    assert!(offline.get("confirmation_status").is_none());
    assert!(offline.get("explorer_url").is_none());
    assert_eq!(offline["broadcast_status"], "not_requested");
    let explorer = format!(
        "https://explorer.solana.com/tx/{}?cluster=devnet",
        submission.signed.signature
    );
    submission.broadcast_status = "submitted";
    submission.confirmation_status = Some("confirmed".into());
    submission.explorer_url = Some(explorer.clone());
    let confirmed = serde_json::to_value(submission).unwrap();
    assert_eq!(confirmed["confirmation_status"], "confirmed");
    assert_eq!(confirmed["explorer_url"], explorer);
}

#[cfg(target_os = "linux")]
#[test]
fn curl_keeps_url_headers_and_body_out_of_argv_and_removes_private_files() {
    use std::{
        net::TcpListener,
        thread,
        time::{Duration, Instant},
    };

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!(
        "https://{}/?api-key={RPC_KEY}",
        listener.local_addr().unwrap()
    );
    let request = thread::spawn(move || {
        https_request(
            "POST",
            &url,
            &[("Authorization", PAT)],
            Some(WEBHOOK_TOKEN.as_bytes()),
        )
    });
    let start = Instant::now();
    let peer = loop {
        match listener.accept() {
            Ok((peer, _)) => break peer,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(3) =>
            {
                thread::sleep(Duration::from_millis(10));
            }
            Err(error) => panic!("waiting for outbound HTTPS request: {error}"),
        }
    };
    let children = fs::read_dir("/proc/self/task")
        .unwrap()
        .filter_map(|task| fs::read_to_string(task.ok()?.path().join("children")).ok())
        .collect::<Vec<_>>()
        .join(" ");
    let (argv, config) = children
        .split_whitespace()
        .find_map(|pid| {
            let argv = fs::read_to_string(format!("/proc/{pid}/cmdline")).ok()?;
            let path = argv.split('\0').find(|arg| {
                arg.starts_with("/tmp/signet-curl-") && arg.ends_with("request.conf")
            })?;
            let config = PathBuf::from(path);
            fs::read_to_string(&config)
                .ok()?
                .contains(RPC_KEY)
                .then_some((argv, config))
        })
        .expect("curl holds the private request config while waiting for TLS");
    for secret in [PAT, RPC_KEY, WEBHOOK_TOKEN] {
        assert!(!argv.contains(secret));
    }
    assert_eq!(
        fs::metadata(&config).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let dir = config.parent().unwrap();
    assert_eq!(
        fs::metadata(dir).unwrap().permissions().mode() & 0o777,
        0o700
    );
    drop(peer);
    let error = request.join().unwrap().unwrap_err();
    for secret in [PAT, RPC_KEY, WEBHOOK_TOKEN] {
        assert!(!error.contains(secret));
    }
    assert!(!dir.exists());
}
