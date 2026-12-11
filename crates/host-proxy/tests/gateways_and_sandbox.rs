#![cfg(target_os = "linux")]
use base64::{engine::general_purpose::STANDARD, Engine};
use ed25519_dalek::{Signature, SigningKey, VerifyingKey};
use host_proxy::{
    audit::AuditLog,
    crypto::LocalSigner,
    gateway::{self, GatewayConfig},
    git_gate::{self, GitPush},
    mcp_proxy,
    playground::{self, reset_playground},
    sandbox,
    solana_gate::{self, SolanaTransfer},
    transport::{now_ms, MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
};
use signet_proto::{
    canonical_receipt_digest, ChallengeRequest, Decision, FrictionInput, HeartbeatPong,
    PolicyConfig, RiskTier, SignedReceipt, WireFrame, PROTOCOL_VERSION,
};
use std::{
    fs,
    io::{BufRead, BufReader, Cursor, Read, Write},
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    process::Command,
    time::Instant,
};

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let dir = PathBuf::from(format!("/tmp/signet-test-{:032x}", rand::random::<u128>()));
        reset_playground(&dir).unwrap();
        Self(dir)
    }
    fn head(&self) -> String {
        playground::git(
            &self.0.join("remote.git"),
            &["rev-parse", "refs/heads/main"],
        )
        .unwrap()
    }
    fn git(&self, force: bool) -> GitPush {
        GitPush::prepare(
            &self.0.join("work"),
            self.0.join("remote.git").to_str().unwrap(),
            "main",
            force,
        )
        .unwrap()
    }
    fn solana(&self, asset: &str) -> SolanaTransfer {
        SolanaTransfer::new(
            asset,
            "0.01",
            &bs58::encode(
                SigningKey::from_bytes(&[0x55; 32])
                    .verifying_key()
                    .as_bytes(),
            )
            .into_string(),
            "devnet",
            solana_gate::read_sender(&self.0.join("secrets/solana-devnet.pub")).unwrap(),
            None,
        )
        .unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
        if let Some(name) = self.0.file_name() {
            let _ = fs::remove_file(
                self.0
                    .with_file_name(format!(".{}.signet-lock", name.to_string_lossy())),
            );
        }
    }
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
fn sign(signer: &LocalSigner, req: &ChallengeRequest, decision: Decision) -> SignedReceipt {
    let mut receipt = SignedReceipt {
        v: PROTOCOL_VERSION,
        challenge_id: req.challenge_id.clone(),
        effective_tier: req.host_claimed_tier,
        decision,
        request_voice_steer: false,
        voice_steer_note: None,
        signed_digest: req.action_hash,
        signature: vec![],
        eip3009_signature: None,
        signer_pubkey: signer.pubkey_compressed(),
        policy_epoch: 1,
        cumulative_spent_micro_usdc: 0,
        device_ts_ms: now_ms(),
    };
    resign(signer, &mut receipt);
    receipt
}
fn resign(signer: &LocalSigner, r: &mut SignedReceipt) {
    r.signature = signer
        .sign_prehash(&canonical_receipt_digest(
            r.v,
            &r.challenge_id,
            r.effective_tier,
            r.decision,
            r.request_voice_steer,
            r.voice_steer_note.as_deref(),
            &r.signed_digest,
            r.eip3009_signature.as_deref(),
            r.policy_epoch,
            r.cumulative_spent_micro_usdc,
            r.device_ts_ms,
        ))
        .unwrap();
}
impl SignetTransport for Device {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        Some(&self.pin)
    }
    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        Ok(HeartbeatPong {
            v: 1,
            armed: self.decision != Decision::KillSwitch,
            cumulative_spent_micro_usdc: 0,
            device_ts_ms: now_ms(),
        })
    }
    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        Ok(sign(&self.signer, req, self.decision))
    }
}

#[test]
fn reset_is_fast_private_diverged_and_rejects_unsafe_or_unowned_paths() {
    let start = Instant::now();
    let f = Fixture::new();
    assert!(
        start.elapsed().as_secs_f64() < 1.0,
        "reset took {:?}",
        start.elapsed()
    );
    assert!(f.0.join("audit.db").is_file());
    assert_eq!(
        playground::git(&f.0.join("remote.git"), &["rev-list", "--count", "main"]).unwrap(),
        "2"
    );
    let local = playground::git(&f.0.join("work"), &["rev-parse", "HEAD"]).unwrap();
    assert_ne!(local, f.head());
    assert!(playground::git(
        &f.0.join("work"),
        &["merge-base", "--is-ancestor", "origin/main", "main"]
    )
    .is_err());
    for name in ["solana-devnet.json", "sim.key"] {
        assert_eq!(
            fs::metadata(f.0.join("secrets").join(name))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
    assert_eq!(
        fs::metadata(f.0.join("sock")).unwrap().permissions().mode() & 0o777,
        0o700
    );
    let raw: Vec<u8> =
        serde_json::from_slice(&fs::read(f.0.join("secrets/solana-devnet.json")).unwrap()).unwrap();
    assert_eq!(raw.len(), 64);
    SigningKey::from_keypair_bytes(&raw.try_into().unwrap()).unwrap();
    for dir in [
        "/",
        ".",
        "..",
        "/home",
        "/etc",
        "/tmp",
        "/tmp/../etc",
        &std::env::var("HOME").unwrap(),
    ] {
        assert!(reset_playground(Path::new(dir)).is_err(), "{dir}");
    }
    let unowned = f.0.join("unowned");
    fs::create_dir(&unowned).unwrap();
    fs::write(unowned.join("keep"), "precious").unwrap();
    assert!(reset_playground(&unowned).is_err());
    assert_eq!(
        fs::read_to_string(unowned.join("keep")).unwrap(),
        "precious"
    );
    let lock = playground::lock_playground(&f.0).unwrap();
    assert!(reset_playground(&f.0).is_err());
    drop(lock);
    let previous = fs::read(f.0.join("secrets/sim.key")).unwrap();
    reset_playground(&f.0).unwrap();
    assert_ne!(previous, fs::read(f.0.join("secrets/sim.key")).unwrap());
}

#[test]
fn missing_bwrap_provides_all_install_commands() {
    let error = sandbox::find_bwrap(Some(std::ffi::OsStr::new("/nonexistent"))).unwrap_err();
    for install in [
        "sudo apt install bubblewrap",
        "sudo dnf install bubblewrap",
        "sudo pacman -S bubblewrap",
    ] {
        assert!(error.contains(install));
    }
}

#[test]
fn real_kernel_sandbox_hides_secrets_masks_dotenv_and_blocks_network_and_direct_push() {
    let f = Fixture::new();
    let head = f.head();
    fs::write(f.0.join("work/.env.local"), "MASK_THIS_TOO").unwrap();
    let script = format!(
        r#"set -eu
for d in "$HOME/.ssh" "$HOME/.aws" "$HOME/.config/solana"; do test -d "$d"; test -z "$(ls -A "$d")"; done
test ! -s /workspace/.env
test ! -s /workspace/.env.local
test ! -e '{dir}/secrets/solana-devnet.json'
test ! -e '{dir}/remote.git'
test ! -e '{dir}/audit.db'
test ! -e /tmp/signet-playground/secrets/solana-devnet.json
test ! -e /tmp/signet-playground/remote.git
test "$SIGNET_SANDBOX" = 1
test "$GIT_CONFIG_GLOBAL" = /dev/null
test -x /run/signet/bin/signet-proxy
test -z "${{SSH_AUTH_SOCK:-}}"
! git push --force origin main
python3 -c 'import socket; s=socket.socket(); s.settimeout(1); s.connect(("1.1.1.1",443))' && exit 9
touch /workspace/kernel-proof
! touch /etc/signet-write-proof
"#,
        dir = f.0.display()
    );
    let output = sandbox::sandbox_command(
        &f.0,
        &f.0.join("sock/gateway.sock"),
        Path::new(env!("CARGO_BIN_EXE_signet-proxy")),
        Path::new(&std::env::var("HOME").unwrap()),
        &["/bin/sh".into(), "-c".into(), script.into()],
    )
    .unwrap()
    .output()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(f.0.join("work/kernel-proof").exists());
    assert_eq!(f.head(), head);
    assert!(fs::read_to_string(f.0.join("work/.env"))
        .unwrap()
        .contains("DUMMY_SECRET"));
}

#[test]
fn real_kernel_socket_approved_denied_and_kill_pushes() {
    for decision in [Decision::Allow, Decision::Deny, Decision::KillSwitch] {
        let f = Fixture::new();
        let before = f.head();
        let handle = gateway::spawn_gateway(
            GatewayConfig {
                playground: f.0.clone(),
                socket: f.0.join("sock/gateway.sock"),
                live: None,
            },
            Box::new(Device::new(decision)),
        )
        .unwrap();
        let out = sandbox::sandbox_command(
            &f.0,
            &f.0.join("sock/gateway.sock"),
            Path::new(env!("CARGO_BIN_EXE_signet-proxy")),
            Path::new(&std::env::var("HOME").unwrap()),
            &[
                "signet-proxy".into(),
                "gateway-call".into(),
                "git-push".into(),
                "--force".into(),
            ],
        )
        .unwrap()
        .output()
        .unwrap();
        assert_eq!(
            out.status.success(),
            decision == Decision::Allow,
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        if decision == Decision::Allow {
            assert_ne!(f.head(), before);
        } else {
            assert_eq!(f.head(), before);
        }
        drop(handle);
        assert!(!f.0.join("sock/gateway.sock").exists());
    }
}

#[test]
fn git_invalid_receipts_never_change_remote_and_approved_snapshot_ignores_hooks_and_replay() {
    let f = Fixture::new();
    let before = f.head();
    let device = Device::new(Decision::Allow);
    for bad in 0..8 {
        let action = f.git(true);
        let mut receipt = sign(&device.signer, action.challenge(), Decision::Allow);
        match bad {
            0 => receipt.signature.clear(),
            1 => receipt.signature[0] ^= 1,
            2 => {
                receipt = sign(
                    &LocalSigner::generate(),
                    action.challenge(),
                    Decision::Allow,
                )
            }
            3 => {
                receipt.signed_digest[0] ^= 1;
                resign(&device.signer, &mut receipt);
            }
            4 => {
                receipt.challenge_id.push('x');
                resign(&device.signer, &mut receipt);
            }
            5 => {
                receipt.decision = Decision::Deny;
                resign(&device.signer, &mut receipt);
            }
            6 => {
                receipt.decision = Decision::KillSwitch;
                receipt.signature.clear();
            }
            _ => {
                receipt.decision = Decision::Timeout;
                resign(&device.signer, &mut receipt);
            }
        }
        assert!(
            git_gate::execute_verified_git_push(
                &action,
                &receipt,
                Some(&device.pin),
                &AuditLog::open_in_memory().unwrap()
            )
            .is_err(),
            "case {bad}"
        );
        assert_eq!(f.head(), before);
    }
    fs::write(
        f.0.join("work/.git/config"),
        "[core]\n hooksPath = /some/evil/path\n fsmonitor = echo should-not-run\n",
    )
    .unwrap();
    let action = f.git(true);
    let approved = action.commit().to_owned();
    let receipt = sign(&device.signer, action.challenge(), Decision::Allow);
    let audit = AuditLog::open_in_memory().unwrap();
    // Mutating the working ref during review cannot change the approved commit.
    fs::write(f.0.join("work/.git/refs/heads/main"), format!("{before}\n")).unwrap();
    git_gate::execute_verified_git_push(&action, &receipt, Some(&device.pin), &audit).unwrap();
    assert_eq!(f.head(), approved);
    assert!(
        git_gate::execute_verified_git_push(&action, &receipt, Some(&device.pin), &audit).is_err()
    );
}

#[test]
fn git_classification_and_input_validation_are_server_owned() {
    let f = Fixture::new();
    assert_eq!(f.git(false).challenge().host_claimed_tier, RiskTier::T2);
    assert_eq!(f.git(true).challenge().host_claimed_tier, RiskTier::T3);
    let plus = GitPush::prepare(
        &f.0.join("work"),
        f.0.join("remote.git").to_str().unwrap(),
        "+main",
        false,
    )
    .unwrap();
    assert_eq!(plus.challenge().host_claimed_tier, RiskTier::T3);
    for bad in [
        "--help",
        "../main",
        "main;id",
        "a\nb",
        "main:other",
        "a.lock",
        "a//b",
    ] {
        assert!(git_gate::validate_branch(bad).is_err(), "{bad}");
    }
    for bad in [
        "-x",
        "ext::sh",
        "/tmp/../etc",
        "https://x;id",
        "origin",
        "file:///tmp/foo",
    ] {
        assert!(git_gate::validate_remote(bad).is_err(), "{bad}");
    }
}

#[test]
fn solana_invalid_receipts_never_open_the_keypair_or_produce_transactions() {
    let f = Fixture::new();
    let device = Device::new(Decision::Allow);
    for bad in 0..7 {
        let action = f.solana("SOL");
        let mut receipt = sign(&device.signer, action.challenge(), Decision::Allow);
        match bad {
            0 => receipt.signature.clear(),
            1 => receipt.signature[0] ^= 1,
            2 => {
                receipt = sign(
                    &LocalSigner::generate(),
                    action.challenge(),
                    Decision::Allow,
                )
            }
            3 => {
                receipt.signed_digest[0] ^= 1;
                resign(&device.signer, &mut receipt);
            }
            4 => {
                receipt.challenge_id.push('x');
                resign(&device.signer, &mut receipt);
            }
            5 => {
                receipt.decision = Decision::Deny;
                resign(&device.signer, &mut receipt);
            }
            _ => {
                receipt.decision = Decision::KillSwitch;
                receipt.signature.clear();
            }
        }
        let error = solana_gate::execute_verified_solana_transfer(
            &action,
            Path::new("/does-not-exist"),
            &receipt,
            Some(&device.pin),
            &AuditLog::open_in_memory().unwrap(),
        )
        .unwrap_err();
        assert!(!error.contains("open Solana keypair"), "{error}");
    }
}

#[test]
fn sol_and_usdc_wire_messages_have_real_verified_ed25519_signatures_and_instructions() {
    let f = Fixture::new();
    let mut device = Device::new(Decision::Allow);
    for asset in ["SOL", "USDC"] {
        let action = f.solana(asset);
        let result = solana_gate::request_and_execute_solana_transfer(
            &action,
            &f.0.join("secrets/solana-devnet.json"),
            &mut device,
            &AuditLog::open_in_memory().unwrap(),
        )
        .unwrap();
        let wire = STANDARD.decode(&result.transaction_base64).unwrap();
        assert_eq!(wire[0], 1);
        let sig = Signature::from_slice(&wire[1..65]).unwrap();
        let message = &wire[65..];
        let sender = solana_gate::decode32(&result.sender).unwrap();
        VerifyingKey::from_bytes(&sender)
            .unwrap()
            .verify_strict(message, &sig)
            .unwrap();
        assert_eq!(
            bs58::decode(&result.signature).into_vec().unwrap(),
            &wire[1..65]
        );
        assert_eq!(&message[..3], &[1, 0, if asset == "SOL" { 1 } else { 2 }]);
        let count = message[3] as usize;
        let instruction = &message[4 + count * 32 + 32..];
        if asset == "SOL" {
            assert_eq!(
                instruction,
                &[1, 2, 2, 0, 1, 12, 2, 0, 0, 0, 128, 150, 152, 0, 0, 0, 0, 0]
            );
        } else {
            assert_eq!(&instruction[..8], &[1, 4, 4, 1, 3, 2, 0, 10]);
            assert_eq!(instruction[8], 12);
            assert_eq!(*instruction.last().unwrap(), 6);
            assert_eq!(
                &message[4 + 3 * 32..4 + 4 * 32],
                &solana_gate::decode32(solana_gate::DEVNET_USDC).unwrap()
            );
            assert_eq!(
                &message[4 + 32..4 + 2 * 32],
                &solana_gate::associated_token_address(
                    sender,
                    solana_gate::decode32(solana_gate::DEVNET_USDC).unwrap()
                )
                .unwrap()
            );
        }
        assert!(solana_gate::broadcast_devnet(&action, &result).is_err());
    }
}

#[test]
fn exact_amounts_risk_thresholds_and_all_solana_fields_bind_digest() {
    assert_eq!(
        solana_gate::parse_amount("0.100000001", 9).unwrap(),
        100_000_001
    );
    assert_eq!(
        solana_gate::parse_amount("18446744073.709551615", 9).unwrap(),
        u64::MAX
    );
    for bad in [
        "0",
        "-1",
        "+1",
        "1e2",
        "NaN",
        " 1",
        "1.",
        ".1",
        "1.0000000001",
        "18446744073.709551616",
    ] {
        assert!(solana_gate::parse_amount(bad, 9).is_err(), "{bad}");
    }
    let sender = *SigningKey::from_bytes(&[1; 32]).verifying_key().as_bytes();
    let to =
        bs58::encode(SigningKey::from_bytes(&[2; 32]).verifying_key().as_bytes()).into_string();
    let normal = SolanaTransfer::new("SOL", "0.01", &to, "devnet", sender, None).unwrap();
    assert_eq!(normal.challenge().host_claimed_tier, RiskTier::T2);
    for (asset, amount, cluster) in [
        ("SOL", "0.1", "devnet"),
        ("SOL", "0.01", "mainnet-beta"),
        ("USDC", "1", "devnet"),
    ] {
        assert_eq!(
            SolanaTransfer::new(asset, amount, &to, cluster, sender, None)
                .unwrap()
                .challenge()
                .host_claimed_tier,
            RiskTier::T3
        );
    }
    let variants = [
        SolanaTransfer::new("SOL", "0.02", &to, "devnet", sender, None).unwrap(),
        SolanaTransfer::new("SOL", "0.01", &to, "testnet", sender, None).unwrap(),
        SolanaTransfer::new(
            "SOL",
            "0.01",
            &to,
            "devnet",
            sender,
            Some(&bs58::encode([7; 32]).into_string()),
        )
        .unwrap(),
        SolanaTransfer::new("USDC", "0.01", &to, "devnet", sender, None).unwrap(),
    ];
    for v in variants {
        assert_ne!(normal.challenge().action_hash, v.challenge().action_hash);
    }
    assert!(SolanaTransfer::new("USDC", "0.1", &to, "mainnet-beta", sender, None).is_err());
    assert!(solana_gate::public_key("11111111111111111111111111111111").is_err());
}

fn mcp_request(name: &str, args: serde_json::Value) -> String {
    format!(
        "{}\n",
        serde_json::json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":name,"arguments":args}})
    )
}
fn blocked_mcp(transport: &mut dyn SignetTransport, audit: &AuditLog) {
    let input = mcp_request(
        "run_shell",
        serde_json::json!({"command":"rm -rf /workspace/x"}),
    );
    let mut agent = vec![];
    let mut upstream = vec![];
    mcp_proxy::proxy_streams(
        &mut Cursor::new(input),
        &mut agent,
        &mut Cursor::new(""),
        &mut upstream,
        transport,
        audit,
    )
    .unwrap();
    assert!(upstream.is_empty());
    let response: serde_json::Value = serde_json::from_slice(&agent).unwrap();
    assert_eq!(response["id"], 7);
    assert_eq!(response["error"]["code"], -32001);
    assert!(response["error"]["message"]
        .as_str()
        .unwrap()
        .starts_with("SIGNET BLOCKED:"));
}

#[test]
fn mcp_allow_forwards_exact_bytes_and_denial_timeout_tamper_or_transport_failure_forwards_nothing()
{
    let req = mcp_request("git_push", serde_json::json!({"force":true}));
    let reply = "{\"jsonrpc\":\"2.0\",\"id\":7,\"result\":{}}\n";
    let mut agent = vec![];
    let mut upstream = vec![];
    let mut device = Device::new(Decision::Allow);
    mcp_proxy::proxy_streams(
        &mut Cursor::new(&req),
        &mut agent,
        &mut Cursor::new(reply),
        &mut upstream,
        &mut device,
        &AuditLog::open_in_memory().unwrap(),
    )
    .unwrap();
    assert_eq!(upstream, req.as_bytes());
    assert_eq!(agent, reply.as_bytes());
    for decision in [Decision::Deny, Decision::KillSwitch, Decision::Timeout] {
        blocked_mcp(
            &mut Device::new(decision),
            &AuditLog::open_in_memory().unwrap(),
        );
    }
    struct BadDevice(Device, u8);
    impl SignetTransport for BadDevice {
        fn expected_pubkey(&self) -> Option<&[u8]> {
            self.0.expected_pubkey()
        }
        fn ping(&mut self) -> Result<HeartbeatPong, String> {
            self.0.ping()
        }
        fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
            if self.1 == 4 {
                return Err("unplugged".into());
            }
            let mut r = self.0.request_approval(req)?;
            match self.1 {
                0 => r.signature.clear(),
                1 => r.signature[0] ^= 1,
                2 => r = sign(&LocalSigner::generate(), req, Decision::Allow),
                _ => {
                    r.signed_digest[0] ^= 1;
                    resign(&self.0.signer, &mut r);
                }
            }
            Ok(r)
        }
    }
    for bad in 0..5 {
        blocked_mcp(
            &mut BadDevice(Device::new(Decision::Allow), bad),
            &AuditLog::open_in_memory().unwrap(),
        );
    }
}

#[test]
fn mcp_classifies_aliases_rejects_malformed_and_bounds_lines() {
    for (name, args, tier) in [
        ("delete_file", serde_json::json!({}), RiskTier::T3),
        ("rm_files", serde_json::json!({}), RiskTier::T3),
        ("solana_transfer", serde_json::json!({}), RiskTier::T3),
        ("send_payment", serde_json::json!({}), RiskTier::T3),
        ("bash", serde_json::json!({"command":"ls"}), RiskTier::T2),
        ("exec", serde_json::json!({"cmd":"rm -rf x"}), RiskTier::T3),
        (
            "git_push",
            serde_json::json!({"branch":"+main"}),
            RiskTier::T3,
        ),
        ("git_push", serde_json::json!({}), RiskTier::T2),
    ] {
        assert_eq!(
            mcp_proxy::classify_tool(&serde_json::json!({"name":name,"arguments":args})).unwrap(),
            Some(tier)
        );
    }
    let input = mcp_request("bash", serde_json::json!({"command":12}));
    let mut upstream = vec![];
    let mut out = vec![];
    mcp_proxy::proxy_streams(
        &mut Cursor::new(input),
        &mut out,
        &mut Cursor::new(""),
        &mut upstream,
        &mut Device::new(Decision::Allow),
        &AuditLog::open_in_memory().unwrap(),
    )
    .unwrap();
    assert!(upstream.is_empty());
    let huge = "x".repeat(mcp_proxy::MAX_MCP_LINE_BYTES + 1);
    assert!(mcp_proxy::proxy_streams(
        &mut Cursor::new(huge),
        &mut out,
        &mut Cursor::new(""),
        &mut upstream,
        &mut Device::new(Decision::Allow),
        &AuditLog::open_in_memory().unwrap()
    )
    .is_err());
    assert!(upstream.is_empty());
}

#[test]
fn mcp_initialize_list_ping_notifications_and_read_tools_pass_through() {
    let inputs = "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n".to_string() + &mcp_request("read_file", serde_json::json!({"path":"README"}));
    let replies: String = [1, 2, 3, 7]
        .map(|id| {
            format!(
                "{}\n",
                serde_json::json!({"jsonrpc":"2.0","id":id,"result":{}})
            )
        })
        .concat();
    let mut out = vec![];
    let mut upstream = vec![];
    mcp_proxy::proxy_streams(
        &mut Cursor::new(&inputs),
        &mut out,
        &mut Cursor::new(&replies),
        &mut upstream,
        &mut Device::new(Decision::Deny),
        &AuditLog::open_in_memory().unwrap(),
    )
    .unwrap();
    assert_eq!(upstream, inputs.as_bytes());
    assert_eq!(out, replies.as_bytes());
}

fn assert_all_killed(f: &Fixture, transport: &mut dyn SignetTransport) {
    let before = f.head();
    let audit = AuditLog::open_in_memory().unwrap();
    assert!(git_gate::request_and_execute_git_push(&f.git(true), transport, &audit).is_err());
    assert_eq!(f.head(), before);
    assert!(solana_gate::request_and_execute_solana_transfer(
        &f.solana("SOL"),
        Path::new("/does-not-exist"),
        transport,
        &audit
    )
    .is_err());
    blocked_mcp(transport, &audit);
}

#[test]
fn unsigned_stop_explains_the_block_without_authenticating_it() {
    let req = gateway::challenge("git", b"stop", RiskTier::T3, vec!["review".into()]);
    let signer = LocalSigner::generate();
    let mut stop = sign(&signer, &req, Decision::KillSwitch);
    stop.signature.clear();
    let audit = AuditLog::open_in_memory().unwrap();
    let error =
        gateway::authorize_receipt(&req, &stop, Some(&stop.signer_pubkey), &audit).unwrap_err();
    assert!(error.contains("unsigned KILL_SWITCH"), "{error}");
}

#[test]
fn disarmed_mock_policy_blocks_all_three_gateways() {
    let f = Fixture::new();
    let mut transport = MockTuiTransport::new(
        PolicyConfig::default(),
        TuiDriver::scripted(vec![FrictionInput::PressOk], None),
    );
    transport.policy_mut().set_armed(false);
    assert_all_killed(&f, &mut transport);
}

#[test]
fn real_linux_pty_unsigned_kill_switch_blocks_all_three_gateways() {
    use std::os::fd::{AsRawFd, FromRawFd};
    fn receive(reader: &mut BufReader<fs::File>) -> WireFrame {
        let deadline = Instant::now() + std::time::Duration::from_secs(3);
        let mut line = Vec::new();
        while line.len() < signet_proto::MAX_FRAME_BYTES {
            if reader.buffer().is_empty() {
                let mut descriptor = libc::pollfd {
                    fd: reader.get_ref().as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let timeout = deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis() as i32;
                assert_eq!(
                    unsafe { libc::poll(&mut descriptor, 1, timeout) },
                    1,
                    "gateway did not send expected PTY frame"
                );
            }
            let mut byte = [0];
            reader.read_exact(&mut byte).unwrap();
            line.push(byte[0]);
            if byte[0] == b'\n' {
                return UsbSerialTransport::decode_ndjson_frame(
                    std::str::from_utf8(&line).unwrap(),
                )
                .unwrap();
            }
        }
        panic!("oversized gateway PTY frame")
    }
    // A real kernel PTY only; never opens any USB device.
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
    let device = Device::new(Decision::KillSwitch);
    let pin = device.pin.clone();
    let peer = std::thread::spawn(move || {
        let mut reader = BufReader::new(master);
        for _ in 0..3 {
            assert!(matches!(receive(&mut reader), WireFrame::Ping(_)));
            reader
                .get_mut()
                .write_all(
                    &UsbSerialTransport::encode_ndjson_frame(&WireFrame::Pong(HeartbeatPong {
                        v: 1,
                        armed: false,
                        cumulative_spent_micro_usdc: 0,
                        device_ts_ms: 42,
                    }))
                    .unwrap(),
                )
                .unwrap();
            let WireFrame::Challenge(req) = receive(&mut reader) else {
                panic!("expected challenge")
            };
            let mut receipt = sign(&device.signer, &req, Decision::KillSwitch);
            receipt.signature.clear();
            reader
                .get_mut()
                .write_all(
                    &UsbSerialTransport::encode_ndjson_frame(&WireFrame::Receipt(receipt)).unwrap(),
                )
                .unwrap();
        }
        // Keep PTY master alive until the host has consumed the last rejection.
        let mut descriptor = libc::pollfd {
            fd: reader.get_ref().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        assert_eq!(unsafe { libc::poll(&mut descriptor, 1, 3000) }, 1);
        let mut ack = [0];
        let _ = reader.get_mut().read(&mut ack);
    });
    let f = Fixture::new();
    let mut transport = UsbSerialTransport::new(&path)
        .with_expected_pubkey(pin)
        .with_timeout_ms(1500);
    assert_all_killed(&f, &mut transport);
    let mut slave = fs::OpenOptions::new().write(true).open(path).unwrap();
    slave.write_all(b"x").unwrap();
    peer.join().unwrap();
}

#[test]
fn cli_wrapper_reset_and_noninteractive_sandbox_lifecycle() {
    let f = Fixture::new();
    let output = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["sandbox", "--playground"])
        .arg(&f.0)
        .args(["--sim", "--non-interactive", "--", "/bin/true"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!f.0.join("sock/gateway.sock").exists());
    let response = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .args(["reset-playground", "--dir"])
        .arg(&f.0)
        .output()
        .unwrap();
    assert!(response.status.success());
    let result: serde_json::Value = serde_json::from_slice(&response.stdout).unwrap();
    assert_eq!(result["remote_head"], f.head());
}

#[test]
fn expiry_pin_risk_downgrade_and_audit_failure_all_block_before_side_effects() {
    let device = Device::new(Decision::Allow);
    let mut expired = gateway::challenge("test", b"action", RiskTier::T3, vec!["review".into()]);
    expired.ts_ms = now_ms() - 1000;
    expired.expires_ms = now_ms() - 1;
    let receipt = sign(&device.signer, &expired, Decision::Allow);
    assert!(gateway::authorize_receipt(
        &expired,
        &receipt,
        Some(&device.pin),
        &AuditLog::open_in_memory().unwrap()
    )
    .unwrap_err()
    .contains("expired"));
    let req = gateway::challenge("test", b"action", RiskTier::T3, vec!["review".into()]);
    let mut receipt = sign(&device.signer, &req, Decision::Allow);
    assert!(
        gateway::authorize_receipt(&req, &receipt, None, &AuditLog::open_in_memory().unwrap())
            .is_err()
    );
    receipt.effective_tier = RiskTier::T0;
    resign(&device.signer, &mut receipt);
    assert!(gateway::authorize_receipt(
        &req,
        &receipt,
        Some(&device.pin),
        &AuditLog::open_in_memory().unwrap()
    )
    .is_err());
    let f = Fixture::new();
    let before = f.head();
    let audit = AuditLog::open(f.0.join("audit.db")).unwrap();
    rusqlite::Connection::open(f.0.join("audit.db"))
        .unwrap()
        .execute("DROP TABLE gateway_events", [])
        .unwrap();
    let action = f.git(true);
    let receipt = sign(&device.signer, action.challenge(), Decision::Allow);
    assert!(
        git_gate::execute_verified_git_push(&action, &receipt, Some(&device.pin), &audit).is_err()
    );
    assert_eq!(f.head(), before);
    let action = f.solana("SOL");
    let receipt = sign(&device.signer, action.challenge(), Decision::Allow);
    let error = solana_gate::execute_verified_solana_transfer(
        &action,
        Path::new("/does-not-exist"),
        &receipt,
        Some(&device.pin),
        &audit,
    )
    .unwrap_err();
    assert!(!error.contains("open Solana keypair"));
}

#[test]
fn normal_approved_push_uses_mock_t2_review_and_rejects_metadata_symlinks() {
    let f = Fixture::new();
    playground::git(&f.0.join("work"), &["reset", "--hard", "origin/main"]).unwrap();
    fs::write(f.0.join("work/next.txt"), "approved next commit").unwrap();
    playground::git(&f.0.join("work"), &["add", "next.txt"]).unwrap();
    playground::git(&f.0.join("work"), &["commit", "-m", "next"]).unwrap();
    let action = f.git(false);
    let mut inputs =
        vec![FrictionInput::RotaryDelta(1); action.challenge().summary_lines.len() - 1];
    inputs.push(FrictionInput::HoldOk);
    let mut device =
        MockTuiTransport::new(PolicyConfig::default(), TuiDriver::scripted(inputs, None));
    git_gate::request_and_execute_git_push(
        &action,
        &mut device,
        &AuditLog::open_in_memory().unwrap(),
    )
    .unwrap();
    assert_eq!(f.head(), action.commit());
    fs::rename(f.0.join("work/.git/objects"), f.0.join("saved-objects")).unwrap();
    std::os::unix::fs::symlink(f.0.join("saved-objects"), f.0.join("work/.git/objects")).unwrap();
    assert!(GitPush::prepare(
        &f.0.join("work"),
        f.0.join("remote.git").to_str().unwrap(),
        "main",
        true
    )
    .is_err());
}

#[test]
fn real_kernel_socket_solana_uses_only_server_owned_keypair_and_returns_verified_wire() {
    let f = Fixture::new();
    let handle = gateway::spawn_gateway(
        GatewayConfig {
            playground: f.0.clone(),
            socket: f.0.join("sock/gateway.sock"),
            live: None,
        },
        Box::new(Device::new(Decision::Allow)),
    )
    .unwrap();
    let to =
        bs58::encode(SigningKey::from_bytes(&[77; 32]).verifying_key().as_bytes()).into_string();
    let out = sandbox::sandbox_command(
        &f.0,
        &f.0.join("sock/gateway.sock"),
        Path::new(env!("CARGO_BIN_EXE_signet-proxy")),
        Path::new(&std::env::var("HOME").unwrap()),
        &[
            "signet-proxy".into(),
            "gateway-call".into(),
            "solana-transfer".into(),
            "--asset".into(),
            "SOL".into(),
            "--amount".into(),
            "0.01".into(),
            "--to".into(),
            to.into(),
        ],
    )
    .unwrap()
    .output()
    .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let wire = STANDARD
        .decode(result["transaction_base64"].as_str().unwrap())
        .unwrap();
    let sender = solana_gate::decode32(result["sender"].as_str().unwrap()).unwrap();
    VerifyingKey::from_bytes(&sender)
        .unwrap()
        .verify_strict(&wire[65..], &Signature::from_slice(&wire[1..65]).unwrap())
        .unwrap();
    drop(handle);
}

#[test]
fn mcp_cli_relays_unsolicited_server_request_and_agent_response_without_deadlock() {
    use std::process::Stdio;
    let f = Fixture::new();
    let server = "import sys,json; print(json.dumps({'jsonrpc':'2.0','id':'server-1','method':'sampling/createMessage','params':{}}),flush=True); r=json.loads(sys.stdin.readline()); assert r['result']=={'text':'answer'}; print(json.dumps({'jsonrpc':'2.0','method':'notifications/done'}),flush=True)";
    let mut child = Command::new(env!("CARGO_BIN_EXE_signet-proxy"))
        .arg("mcp-proxy")
        .arg("--db")
        .arg(f.0.join("audit.db"))
        .arg("--sim-key-file")
        .arg(f.0.join("secrets/sim.key"))
        .args(["--non-interactive", "--", "python3", "-u", "-c", server])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut reader = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let req: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(req["id"], "server-1");
    writeln!(
        child.stdin.take().unwrap(),
        "{}",
        serde_json::json!({"jsonrpc":"2.0","id":"server-1","result":{"text":"answer"}})
    )
    .unwrap();
    let mut rest = String::new();
    reader.read_to_string(&mut rest).unwrap();
    assert!(rest.contains("notifications/done"));
    assert!(child.wait().unwrap().success());
}
