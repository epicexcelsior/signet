use std::io::{self, Read};
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use signet_proto::{
    keccak256, ActionKind, AllowedRecipient, ChallengeRequest, FrictionInput, PolicyConfig,
    RiskTier, HEARTBEAT_TIMEOUT_MS, PROTOCOL_VERSION,
};

use host_proxy::audit::AuditLog;
use host_proxy::ble_transport::BleTransport;
use host_proxy::claude_hook::{handle_claude_pre_tool_use, ClaudeHookInput, ClaudeHookOutput};
use host_proxy::crypto::{verify_receipt, LocalSigner};
use host_proxy::live_env::{self, LiveConfig};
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
    about = "Signet host proxy for Dabao approvals, sandbox gateways, and x402 payments"
)]
struct Cli {
    /// Use the untrusted ESP32-C6 BLE bridge at this BlueZ address.
    #[arg(long, global = true, value_name = "ADDRESS")]
    ble: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Open Mission Control on localhost (offline simulator by default).
    Serve {
        #[arg(long, default_value_t = 8787)]
        port: u16,
        #[arg(long, conflicts_with = "sim", value_name = "PATH")]
        usb: Option<String>,
        #[arg(long, conflicts_with = "usb")]
        sim: bool,
        #[arg(long, requires = "usb", value_name = "HEX")]
        expected_pubkey: Option<String>,
        #[arg(long, default_value = host_proxy::playground::DEFAULT_PLAYGROUND)]
        playground: PathBuf,
        /// Load host configuration from ~/.config/signet-live.env.
        #[arg(long)]
        live: bool,
        /// Load live configuration from an alternate private host file.
        #[arg(long, value_name = "PATH")]
        live_env: Option<PathBuf>,
        /// Optional Kev one-way escalation URL (e.g. http://127.0.0.1:8009).
        #[arg(long, value_name = "URL")]
        kev_url: Option<String>,
        /// Optional declarative connectors.toml file for read-only display in Mission Control.
        #[arg(long, value_name = "PATH")]
        connectors: Option<PathBuf>,
    },
    #[command(flatten)]
    Gateways(Box<host_proxy::gateway_cli::GatewayCommands>),
    /// Claude Code PreToolUse hook (reads hook JSON from stdin, outputs permissionDecision JSON).
    HookClaude {
        #[arg(long, default_value = "signet_audit.db")]
        db: PathBuf,
        /// Use physical Dabao USB-CDC serial path instead of MockTuiTransport.
        #[arg(long, value_name = "PATH")]
        usb: Option<String>,
        /// Hex-encoded SEC1 signer public key to pin for USB or BLE (required for BLE).
        #[arg(long, value_name = "HEX")]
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
        /// Hex-encoded SEC1 signer public key to pin for USB or BLE (required for BLE).
        #[arg(long, value_name = "HEX")]
        expected_pubkey: Option<String>,
        /// Path to a 32-byte secp256k1 simulator key file (simulator mode only).
        #[arg(long, conflicts_with = "usb", value_name = "PATH")]
        sim_key_file: Option<PathBuf>,
        /// Use interactive simulator input for the T3 trap prompt.
        #[arg(long)]
        interactive: bool,
    },
    /// Check the Dabao USB-CDC or BLE link.
    Ping {
        #[arg(long, required_unless_present = "ble", value_name = "PATH")]
        usb: Option<String>,
        #[arg(long, default_value_t = HEARTBEAT_TIMEOUT_MS)]
        timeout_ms: u64,
    },
    /// Diagnose link readiness and the autonomous T0 budget using only a heartbeat (zero OWC ticks).
    Doctor {
        #[arg(long, required_unless_present = "ble", value_name = "PATH")]
        usb: Option<String>,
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
    let ble = cli.ble;
    if ble.is_some()
        && !matches!(
            &cli.command,
            Commands::Ping { .. }
                | Commands::Doctor { .. }
                | Commands::HookClaude { .. }
                | Commands::DemoX402 { .. }
        )
    {
        eprintln!("signet-proxy error: --ble supports ping, doctor, hook-claude and demo-x402");
        std::process::exit(1);
    }
    let res = match cli.command {
        Commands::Serve {
            port,
            usb,
            sim: _,
            expected_pubkey,
            playground,
            live,
            live_env,
            kev_url,
            connectors,
        } => parse_optional_pubkey(expected_pubkey).and_then(|pin| {
            let (live, live_config_path) = if live || live_env.is_some() {
                let path = live_env::config_path(live_env.as_deref())?;
                (Some(LiveConfig::load(&path)?), Some(path))
            } else {
                (None, None)
            };
            let server =
                host_proxy::cockpit::spawn_cockpit_server(host_proxy::cockpit::CockpitConfig {
                    port,
                    playground,
                    usb,
                    expected_pubkey: pin,
                    live,
                    live_config_path,
                    kev_url,
                    connectors_path: connectors,
                })?;
            println!("Signet Mission Control: http://{}", server.addr);
            server.run()
        }),
        Commands::Gateways(command) => host_proxy::gateway_cli::run(*command),
        Commands::HookClaude {
            db,
            usb,
            expected_pubkey,
            sim_key_file,
            non_interactive,
        } => {
            cmd_hook_claude(db, usb, ble, expected_pubkey, sim_key_file, non_interactive);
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
        } => cmd_demo_x402(db, usb, ble, expected_pubkey, sim_key_file, interactive),
        Commands::Ping { usb, timeout_ms } => cmd_ping(usb, ble, timeout_ms),
        Commands::Doctor { usb, timeout_ms } => cmd_doctor(usb, ble, timeout_ms),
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
    ble: Option<String>,
    expected_pubkey: Option<String>,
    sim_key_file: Option<PathBuf>,
    non_interactive: bool,
) {
    let output = read_claude_hook(db, usb, ble, expected_pubkey, sim_key_file, non_interactive)
        .unwrap_or_else(|err| ClaudeHookOutput::fail_closed(&err));
    let json = serde_json::to_string(&output).unwrap_or_else(|_| {
        r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny","permissionDecisionReason":"SIGNET FAIL-CLOSED: cannot encode hook response"}}"#.into()
    });
    println!("{json}");
}

fn read_claude_hook(
    db: PathBuf,
    usb: Option<String>,
    ble: Option<String>,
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

    let (output, _receipt) = if let Some(mut transport) =
        physical_transport(usb, ble, expected_pubkey, sim_key_file.is_some())?
    {
        handle_claude_pre_tool_use(&input, transport.as_mut(), &audit)?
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

fn cmd_ping(usb: Option<String>, ble: Option<String>, timeout_ms: u64) -> Result<(), String> {
    let pong = link_ping(usb, ble, timeout_ms)?;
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

fn cmd_doctor(usb: Option<String>, ble: Option<String>, timeout_ms: u64) -> Result<(), String> {
    use signet_proto::{oled_scene::DEMO_CAP_MICRO_USDC, OWC_QUANTUM_MICRO_USDC};

    // Inspect sysfs without toggling CDC line state. The heartbeat opens the
    // device once and checks actual read/write access on that same descriptor.
    #[cfg(target_os = "linux")]
    if let Some(device) = usb.as_deref() {
        use host_proxy::transport::{detect_boot1_hint_from_sysfs, usb_identity_from_sysfs};
        use std::path::Path;
        let sysfs = Path::new("/sys/class/tty");
        let path = Path::new(device);
        if let Some(hint) = detect_boot1_hint_from_sysfs(sysfs, path) {
            return Err(format!("FAIL-CLOSED: {hint}"));
        }
        match usb_identity_from_sysfs(sysfs, path) {
            Some((vendor, product)) if vendor == "1d50" && product == "6197" => {
                println!("OK: USB 1d50:6197 (Xous)");
            }
            identity => println!(
                "NOTE: non-sysfs/PTY or other USB identity {identity:?}; continuing to ping"
            ),
        }
    }
    let pong = link_ping(usb, ble, timeout_ms)?;
    let spent = pong.cumulative_spent_micro_usdc;
    // A v1 Pong carries spend but no policy epoch. This is a projection for
    // the paired demo firmware. The vault enforces the actual policy.
    let ticks = spent.div_ceil(OWC_QUANTUM_MICRO_USDC);
    let cap_ticks = DEMO_CAP_MICRO_USDC / OWC_QUANTUM_MICRO_USDC;
    let remaining_runs = DEMO_CAP_MICRO_USDC.saturating_sub(spent) / 50_000;
    println!(
        "Dabao doctor: armed={} | spent=${}.{:06} ({} micro-USDC) | demo cap estimate | owc_ticks_used={}/{cap_ticks} | remaining $0.05 T0 runs={} | device_ts_ms={}",
        pong.armed,
        spent / 1_000_000,
        spent % 1_000_000,
        spent,
        ticks,
        remaining_runs,
        pong.device_ts_ms
    );
    if !pong.armed {
        return Err("FAIL-CLOSED: Dabao is disarmed (red PC8 toggle open); close the red toggle to ARMED and re-run doctor.".into());
    }
    if remaining_runs <= 3 {
        eprintln!("WARNING: only {remaining_runs} autonomous $0.05 T0 runs remain before the {cap_ticks}-tick demo cap.");
    }
    Ok(())
}

fn link_ping(
    usb: Option<String>,
    ble: Option<String>,
    timeout_ms: u64,
) -> Result<signet_proto::HeartbeatPong, String> {
    match (usb, ble) {
        (None, Some(address)) => BleTransport::new(address)
            .with_timeout_ms(timeout_ms)
            .ping(),
        (Some(device), None) => UsbSerialTransport::new(device)
            .with_timeout_ms(timeout_ms)
            .ping(),
        _ => Err("choose exactly one of --usb PATH or --ble ADDRESS".into()),
    }
}

fn physical_transport(
    usb: Option<String>,
    ble: Option<String>,
    expected_pubkey: Option<String>,
    has_sim_key: bool,
) -> Result<Option<Box<dyn SignetTransport>>, String> {
    match (usb, ble) {
        (Some(_), Some(_)) => Err("--usb and --ble are mutually exclusive".into()),
        (_, Some(_)) if has_sim_key => Err("--sim-key-file cannot be used with --ble".into()),
        (None, Some(address)) => {
            let pin = parse_optional_pubkey(expected_pubkey)?
                .ok_or("BLE approvals require --expected-pubkey HEX")?;
            Ok(Some(Box::new(
                BleTransport::new(address).with_expected_pubkey(pin),
            )))
        }
        (Some(device), None) => Ok(Some(Box::new(usb_transport(device, expected_pubkey)?))),
        (None, None) if expected_pubkey.is_some() => {
            Err("--expected-pubkey requires --usb or --ble".into())
        }
        (None, None) => Ok(None),
    }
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
    ble: Option<String>,
    expected_pubkey: Option<String>,
    sim_key_file: Option<PathBuf>,
    interactive: bool,
) -> Result<(), String> {
    let audit = AuditLog::open(&db)?;
    if let Some(mut transport) =
        physical_transport(usb, ble, expected_pubkey, sim_key_file.is_some())?
    {
        return run_x402_demo(transport.as_mut(), &audit);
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
