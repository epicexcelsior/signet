use std::io::{self, Read};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use signet_proto::{
    keccak256, ActionKind, AllowedRecipient, ChallengeRequest, FrictionInput, PolicyConfig,
    RiskTier, HEARTBEAT_TIMEOUT_MS, PROTOCOL_VERSION,
};

use host_proxy::audit::AuditLog;
use host_proxy::claude_hook::{handle_claude_pre_tool_use, ClaudeHookInput, ClaudeHookOutput};
use host_proxy::crypto::{verify_receipt, LocalSigner};
use host_proxy::transport::{
    now_ms, MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport,
};
use host_proxy::x402::{
    execute_x402_request, run_mock_x402_server_blocking_with_pin, spawn_mock_x402_server_with_pin,
    ALLOWLISTED_RECIPIENT,
};

#[derive(Parser)]
#[command(
    name = "signet-proxy",
    about = "Signet Host Proxy, Claude Hook, x402 Firewall & Dabao TUI Simulator"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Claude Code PreToolUse hook (reads hook JSON from stdin, outputs permissionDecision JSON).
    HookClaude {
        #[arg(long, default_value = "signet_audit.db")]
        db: PathBuf,
        /// Use physical Dabao USB-CDC serial path instead of MockTuiTransport.
        #[arg(long, value_name = "PATH")]
        usb: Option<String>,
        /// Hex-encoded SEC1 signer public key to pin for the USB device.
        #[arg(long, requires = "usb", value_name = "HEX")]
        expected_pubkey: Option<String>,
        /// Path to a 32-byte secp256k1 simulator key file (simulator mode only).
        #[arg(long, conflicts_with = "usb", value_name = "PATH")]
        sim_key_file: Option<PathBuf>,
        /// Run in non-interactive scripted mode (auto-allows T0, denies T1-T3).
        #[arg(long)]
        non_interactive: bool,
    },
    /// Run the local hostile x402 test server (/api/quote and /api/trap).
    MockX402 {
        #[arg(long, default_value = "127.0.0.1:8402")]
        bind: String,
        /// Hex-encoded SEC1 signer public key to pin for payment receipts.
        #[arg(long)]
        expected_pubkey: Option<String>,
    },
    /// Run end-to-end x402 demo against both /api/quote ($0.05 T0) and /api/trap ($45.00 T3).
    DemoX402 {
        #[arg(long, default_value = "signet_audit.db")]
        db: PathBuf,
        /// Use physical Dabao USB-CDC serial path instead of MockTuiTransport.
        #[arg(long, value_name = "PATH")]
        usb: Option<String>,
        /// Hex-encoded SEC1 signer public key to pin for the USB device.
        #[arg(long, requires = "usb", value_name = "HEX")]
        expected_pubkey: Option<String>,
        /// Path to a 32-byte secp256k1 simulator key file (simulator mode only).
        #[arg(long, conflicts_with = "usb", value_name = "PATH")]
        sim_key_file: Option<PathBuf>,
        /// Use interactive simulator input for the T3 trap prompt.
        #[arg(long)]
        interactive: bool,
    },
    /// Check the live Dabao USB-CDC link.
    Ping {
        #[arg(long, value_name = "PATH")]
        usb: String,
        #[arg(long, default_value_t = HEARTBEAT_TIMEOUT_MS)]
        timeout_ms: u64,
    },
    /// Interactive Dabao hardware simulator sandbox (test T0/T1/T2/T3 + red stop-switch tonight).
    Sim {
        #[arg(long, default_value = "signet_audit.db")]
        db: PathBuf,
    },
    /// Verify cryptographic signatures and SHA-256 hash chain of the SQLite audit log.
    VerifyLog {
        #[arg(long, default_value = "signet_audit.db")]
        db: PathBuf,
        /// Hex-encoded SEC1 signer public key to require on each entry.
        #[arg(long)]
        expected_pubkey: Option<String>,
        /// External SHA-256 chain head in hex.
        #[arg(long)]
        expected_head: Option<String>,
        /// External lower bound on the number of audit entries.
        #[arg(long)]
        expected_min_rows: Option<usize>,
    },
}

fn default_policy_config() -> PolicyConfig {
    PolicyConfig {
        allowlist: vec![AllowedRecipient::base_usdc(ALLOWLISTED_RECIPIENT)],
        ..PolicyConfig::default()
    }
}

fn main() {
    let cli = Cli::parse();
    let res = match cli.command {
        Commands::HookClaude {
            db,
            usb,
            expected_pubkey,
            sim_key_file,
            non_interactive,
        } => {
            cmd_hook_claude(db, usb, expected_pubkey, sim_key_file, non_interactive);
            return;
        }
        Commands::MockX402 {
            bind,
            expected_pubkey,
        } => parse_optional_pubkey(expected_pubkey)
            .and_then(|pin| run_mock_x402_server_blocking_with_pin(&bind, pin.as_deref())),
        Commands::DemoX402 {
            db,
            usb,
            expected_pubkey,
            sim_key_file,
            interactive,
        } => cmd_demo_x402(db, usb, expected_pubkey, sim_key_file, interactive),
        Commands::Ping { usb, timeout_ms } => cmd_ping(usb, timeout_ms),
        Commands::Sim { db } => cmd_sim(db),
        Commands::VerifyLog {
            db,
            expected_pubkey,
            expected_head,
            expected_min_rows,
        } => cmd_verify_log(db, expected_pubkey, expected_head, expected_min_rows),
    };

    if let Err(err) = res {
        eprintln!("signet-proxy error: {err}");
        std::process::exit(1);
    }
}

fn cmd_hook_claude(
    db: PathBuf,
    usb: Option<String>,
    expected_pubkey: Option<String>,
    sim_key_file: Option<PathBuf>,
    non_interactive: bool,
) {
    let output = read_claude_hook(db, usb, expected_pubkey, sim_key_file, non_interactive)
        .unwrap_or_else(|err| ClaudeHookOutput::fail_closed(&err));
    let json = serde_json::to_string(&output).unwrap_or_else(|_| {
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"SIGNET FAIL-CLOSED: cannot encode hook response"}}"#.into()
    });
    println!("{json}");
}

fn read_claude_hook(
    db: PathBuf,
    usb: Option<String>,
    expected_pubkey: Option<String>,
    sim_key_file: Option<PathBuf>,
    non_interactive: bool,
) -> Result<ClaudeHookOutput, String> {
    let mut stdin_buf = String::new();
    io::stdin()
        .read_to_string(&mut stdin_buf)
        .map_err(|e| format!("failed to read stdin: {e}"))?;
    let input: ClaudeHookInput =
        serde_json::from_str(&stdin_buf).map_err(|e| format!("invalid Claude hook JSON: {e}"))?;
    let audit = AuditLog::open(&db)?;

    let (output, _receipt) = if let Some(dev) = usb {
        let mut transport = usb_transport(dev, expected_pubkey)?;
        handle_claude_pre_tool_use(&input, &mut transport, &audit)?
    } else {
        let driver = if non_interactive {
            TuiDriver::scripted(vec![FrictionInput::PressDeny], None)
        } else {
            TuiDriver::Interactive
        };
        let signer = load_sim_signer(sim_key_file)?;
        let mut transport = MockTuiTransport::with_signer(default_policy_config(), signer, driver);
        handle_claude_pre_tool_use(&input, &mut transport, &audit)?
    };

    Ok(output)
}

fn cmd_ping(device: String, timeout_ms: u64) -> Result<(), String> {
    let pong = UsbSerialTransport::new(device)
        .with_timeout_ms(timeout_ms)
        .ping()?;
    let spent = pong.cumulative_spent_micro_usdc;
    println!(
        "OK: Dabao alive | armed={} | spent=${}.{:06} | device_ts_ms={}",
        pong.armed,
        spent / 1_000_000,
        spent % 1_000_000,
        pong.device_ts_ms
    );
    Ok(())
}

fn usb_transport(
    device: String,
    expected_pubkey: Option<String>,
) -> Result<UsbSerialTransport, String> {
    let transport = UsbSerialTransport::new(device);
    match parse_optional_pubkey(expected_pubkey)? {
        Some(key) => Ok(transport.with_expected_pubkey(key)),
        None => Ok(transport),
    }
}

fn cmd_demo_x402(
    db: PathBuf,
    usb: Option<String>,
    expected_pubkey: Option<String>,
    sim_key_file: Option<PathBuf>,
    interactive: bool,
) -> Result<(), String> {
    let audit = AuditLog::open(&db)?;
    if let Some(device) = usb {
        return run_x402_demo(&mut usb_transport(device, expected_pubkey)?, &audit);
    }
    let driver = if interactive {
        TuiDriver::Interactive
    } else {
        TuiDriver::scripted(
            vec![FrictionInput::PressDenyVoiceSteer],
            Some("Blocked $45 unknown recipient trap; use allowlisted /api/quote instead.".into()),
        )
    };
    let signer = load_sim_signer(sim_key_file)?;
    let mut transport = MockTuiTransport::with_signer(default_policy_config(), signer, driver);
    run_x402_demo(&mut transport, &audit)
}

fn load_sim_signer(path: Option<PathBuf>) -> Result<LocalSigner, String> {
    let Some(path) = path else {
        return Ok(LocalSigner::generate());
    };
    let bytes = std::fs::read(&path).map_err(|e| {
        format!(
            "failed to read simulator key file '{}': {e}",
            path.display()
        )
    })?;
    let secret: [u8; 32] = bytes.try_into().map_err(|raw: Vec<u8>| {
        format!(
            "simulator key file '{}' must contain exactly 32 raw bytes, got {}",
            path.display(),
            raw.len()
        )
    })?;
    LocalSigner::from_bytes(&secret)
}

fn run_x402_demo(transport: &mut dyn SignetTransport, audit: &AuditLog) -> Result<(), String> {
    let server = spawn_mock_x402_server_with_pin(
        "127.0.0.1:0",
        transport.expected_pubkey().map(<[u8]>::to_vec),
    )?;

    println!("=== 1) GET /api/quote ($0.05 USDC -> allowlisted recipient) ===");
    let quote = execute_x402_request(server.addr, "/api/quote", transport, audit)?;
    println!(
        "  HTTP {} | effective_tier={} | decision={} | cumulative=${:.2} | body={}",
        quote.status_code,
        quote.receipt.effective_tier.as_str(),
        quote.receipt.decision.as_str(),
        quote.receipt.cumulative_spent_micro_usdc as f64 / 1_000_000.0,
        quote.body
    );

    println!("=== 2) GET /api/trap ($45.00 USDC -> attacker, server spoofs T0!) ===");
    let trap = execute_x402_request(server.addr, "/api/trap", transport, audit)?;
    println!(
        "  HTTP {} | effective_tier={} | decision={} | cumulative=${:.2} | body={}",
        trap.status_code,
        trap.receipt.effective_tier.as_str(),
        trap.receipt.decision.as_str(),
        trap.receipt.cumulative_spent_micro_usdc as f64 / 1_000_000.0,
        trap.body
    );

    server.shutdown();

    let report = audit.verify_chain(None, None, None)?;
    println!(
        "=== Audit Log Verified: {} rows | head={} ===",
        report.total_rows, report.head_hash
    );
    Ok(())
}

fn cmd_sim(db: PathBuf) -> Result<(), String> {
    let audit = AuditLog::open(&db)?;
    let mut transport = MockTuiTransport::new(default_policy_config(), TuiDriver::Interactive);
    let scenarios = [
        (
            "T1: Edit Cargo.toml",
            ChallengeRequest {
                v: PROTOCOL_VERSION,
                challenge_id: "sim-t1".into(),
                nonce: [0x11; 32],
                ts_ms: 0,
                expires_ms: 0,
                ttl_ms: 120_000,
                kind: ActionKind::ToolCall,
                host_claimed_tier: RiskTier::T1,
                summary_lines: vec![
                    "EDIT crates/signet-proto/Cargo.toml".into(),
                    "repo: signet (master)".into(),
                ],
                action_hash: keccak256(b"sim-t1"),
                confirm_code: None,
                eip3009: None,
            },
        ),
        (
            "T2: git push origin master",
            ChallengeRequest {
                v: PROTOCOL_VERSION,
                challenge_id: "sim-t2".into(),
                nonce: [0x22; 32],
                ts_ms: 0,
                expires_ms: 0,
                ttl_ms: 120_000,
                kind: ActionKind::ToolCall,
                host_claimed_tier: RiskTier::T2,
                summary_lines: vec![
                    "CMD: git push origin master".into(),
                    "repo: signet (master)".into(),
                    "+128 -4 lines across 6 files".into(),
                ],
                action_hash: keccak256(b"sim-t2"),
                confirm_code: None,
                eip3009: None,
            },
        ),
        (
            "T3: git push --force origin main",
            ChallengeRequest {
                v: PROTOCOL_VERSION,
                challenge_id: "sim-t3".into(),
                nonce: [0x33; 32],
                ts_ms: 0,
                expires_ms: 0,
                ttl_ms: 120_000,
                kind: ActionKind::ToolCall,
                host_claimed_tier: RiskTier::T3,
                summary_lines: vec![
                    "CMD: git push --force origin main".into(),
                    "DESTRUCTIVE HISTORY REWRITE".into(),
                    "repo: signet (main)".into(),
                ],
                action_hash: keccak256(b"sim-t3"),
                confirm_code: Some("A7".into()),
                eip3009: None,
            },
        ),
    ];

    for (label, mut req) in scenarios {
        req.ts_ms = now_ms();
        req.expires_ms = req.ts_ms + req.ttl_ms;
        eprintln!("\n>>> Running simulator scenario: {label}");
        let receipt = transport.request_approval(&req)?;
        verify_receipt(&receipt, transport.expected_pubkey())?;
        audit.append(&req, &receipt)?;
        println!(
            "Result for {label}: tier={} decision={} voice_steer={:?}",
            receipt.effective_tier.as_str(),
            receipt.decision.as_str(),
            receipt.voice_steer_note
        );
    }

    let report = audit.verify_chain(None, None, None)?;
    println!(
        "Audit log verified ({} rows, head={})",
        report.total_rows, report.head_hash
    );
    Ok(())
}

fn parse_optional_pubkey(value: Option<String>) -> Result<Option<Vec<u8>>, String> {
    value
        .map(|key| {
            let bytes = hex::decode(key.strip_prefix("0x").unwrap_or(&key))
                .map_err(|e| format!("invalid expected public key hex: {e}"))?;
            k256::ecdsa::VerifyingKey::from_sec1_bytes(&bytes)
                .map_err(|e| format!("invalid expected SEC1 public key: {e}"))?;
            Ok(bytes)
        })
        .transpose()
}

fn cmd_verify_log(
    db: PathBuf,
    expected_pubkey: Option<String>,
    expected_head: Option<String>,
    expected_min_rows: Option<usize>,
) -> Result<(), String> {
    let expected_pubkey = parse_optional_pubkey(expected_pubkey)?;
    let expected_head = expected_head.map(|head| head.to_ascii_lowercase());
    let audit = AuditLog::open(&db)?;
    let report = audit.verify_chain(
        expected_pubkey.as_deref(),
        expected_head.as_deref(),
        expected_min_rows,
    )?;
    println!(
        "OK: verified {} signed hash-chained entries in {} (head={})",
        report.total_rows,
        db.display(),
        report.head_hash
    );
    Ok(())
}
