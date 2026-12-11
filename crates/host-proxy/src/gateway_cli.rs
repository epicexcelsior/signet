use crate::{
    audit::AuditLog,
    crypto::LocalSigner,
    gateway::{self, GatewayCall, GatewayConfig},
    gh_issue_gate, git_gate,
    live_env::{self, LiveConfig},
    playground::DEFAULT_PLAYGROUND,
    sandbox, solana_gate,
    transport::{MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
    webhook_gate,
};
use clap::{Args, Subcommand};
use signet_proto::{FrictionInput, PolicyConfig};
use std::{ffi::OsString, path::PathBuf};

#[derive(Args)]
pub struct LiveArgs {
    /// Load host configuration from ~/.config/signet-live.env.
    #[arg(long)]
    live: bool,
    /// Use a private host configuration file at this path.
    #[arg(long)]
    live_env: Option<PathBuf>,
}

impl LiveArgs {
    fn load(&self) -> Result<Option<(PathBuf, LiveConfig)>, String> {
        if self.live || self.live_env.is_some() {
            let path = live_env::config_path(self.live_env.as_deref())?;
            let config = LiveConfig::load(&path)?;
            Ok(Some((path, config)))
        } else {
            Ok(None)
        }
    }
}

#[derive(Args)]
pub struct ApprovalArgs {
    #[arg(long, requires = "expected_pubkey", conflicts_with = "sim_key_file")]
    usb: Option<String>,
    #[arg(long, requires = "usb")]
    expected_pubkey: Option<String>,
    #[arg(long, conflicts_with = "usb")]
    sim_key_file: Option<PathBuf>,
    /// Simulator denies all gated actions without prompting.
    #[arg(long)]
    non_interactive: bool,
}
impl ApprovalArgs {
    fn transport(&self) -> Result<Box<dyn SignetTransport + Send>, String> {
        if let Some(usb) = &self.usb {
            let raw = self
                .expected_pubkey
                .as_deref()
                .ok_or("USB gateways require --expected-pubkey")?;
            let pin =
                hex::decode(raw.strip_prefix("0x").unwrap_or(raw)).map_err(|e| e.to_string())?;
            k256::ecdsa::VerifyingKey::from_sec1_bytes(&pin).map_err(|e| e.to_string())?;
            return Ok(Box::new(
                UsbSerialTransport::new(usb).with_expected_pubkey(pin),
            ));
        }
        let path = self
            .sim_key_file
            .clone()
            .unwrap_or_else(|| PathBuf::from(DEFAULT_PLAYGROUND).join("secrets/sim.key"));
        crate::playground::validate_state_file(&path)?;
        let raw: [u8; 32] = std::fs::read(&path)
            .map_err(|e| format!("read simulator key: {e}; run reset-playground first"))?
            .try_into()
            .map_err(|_| "simulator key must be exactly 32 bytes")?;
        let signer = LocalSigner::from_bytes(&raw)?;
        let driver = if self.non_interactive {
            TuiDriver::scripted(vec![FrictionInput::PressDeny], None)
        } else {
            TuiDriver::Interactive
        };
        Ok(Box::new(MockTuiTransport::with_signer(
            PolicyConfig::default(),
            signer,
            driver,
        )))
    }
}

#[derive(Args)]
pub struct SolanaArgs {
    #[arg(long)]
    asset: String,
    #[arg(long)]
    amount: String,
    #[arg(long)]
    to: Option<String>,
    #[arg(long, default_value = "devnet")]
    cluster: String,
    #[arg(long)]
    blockhash: Option<String>,
}
impl SolanaArgs {
    fn call(self) -> GatewayCall {
        GatewayCall::SolanaTransfer {
            asset: self.asset,
            amount: self.amount,
            to: self.to.unwrap_or_default(),
            cluster: self.cluster,
            blockhash: self.blockhash,
        }
    }
}

#[derive(Subcommand)]
pub enum GatewayClientCommand {
    ConnectorCall {
        #[arg(long)]
        name: String,
        #[arg(long)]
        body: Option<String>,
    },
    GitPush {
        #[arg(long, default_value = "main")]
        branch: String,
        #[arg(long)]
        force: bool,
    },
    SolanaTransfer(SolanaArgs),
    GhIssueRead {
        #[arg(long)]
        issue: u64,
    },
    GhIssueComment {
        #[arg(long)]
        issue: u64,
        #[arg(long, required_unless_present = "close")]
        body: Option<String>,
        #[arg(long)]
        close: bool,
    },
    WebhookSend {
        #[arg(long)]
        channel: String,
        #[arg(long)]
        message: String,
    },
}

#[derive(Subcommand)]
pub enum GatewayCommands {
    /// Run bare OpenCode inside bwrap with host-allowlisted LLM egress.
    RunOpencodeDemo {
        #[arg(long, default_value = DEFAULT_PLAYGROUND)]
        playground: PathBuf,
        #[arg(long, conflicts_with = "usb")]
        sim: bool,
        #[command(flatten)]
        approval: ApprovalArgs,
        #[command(flatten)]
        live: LiveArgs,
        #[arg(long)]
        kev_url: Option<String>,
        #[arg(long)]
        model: Option<String>,
        #[arg(long)]
        allow_openrouter: bool,
        #[arg(long)]
        prompt: Option<String>,
        #[arg(long)]
        connectors: Option<PathBuf>,
        #[arg(long)]
        dry_run: bool,
    },
    /// Print JSON wrapper snippets. Replace MCP_UPSTREAM_COMMAND with your server.
    InitMcp {
        #[arg(long, conflicts_with = "sim")]
        usb: Option<String>,
        #[arg(long, requires = "usb")]
        expected_pubkey: Option<String>,
        #[arg(long)]
        sim: bool,
        #[arg(long, default_value = "all", value_parser = ["all","opencode","claude","cursor","codex"])]
        client: String,
        #[arg(long)]
        kev_url: Option<String>,
        #[arg(long)]
        connectors: Option<PathBuf>,
    },
    /// Internal loopback-to-Unix adapter, only usable inside the sandbox.
    #[command(hide = true)]
    LlmBridge {
        #[arg(long)]
        sock: PathBuf,
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// Recreate a disposable, offline demo under /tmp (never resets unmarked data).
    ResetPlayground {
        #[arg(long, default_value = DEFAULT_PLAYGROUND)]
        dir: PathBuf,
    },
    /// Run a command with kernel network and filesystem isolation.
    Sandbox {
        #[arg(long)]
        connectors: Option<PathBuf>,
        #[arg(long, default_value = DEFAULT_PLAYGROUND)]
        playground: PathBuf,
        #[arg(long)]
        socket: Option<PathBuf>,
        #[arg(long, conflicts_with = "usb")]
        sim: bool,
        #[command(flatten)]
        approval: ApprovalArgs,
        #[command(flatten)]
        live: LiveArgs,
        #[arg(long)]
        reset: bool,
        #[arg(last = true, required = true)]
        command: Vec<OsString>,
    },
    /// Ask the out-of-sandbox gateway to execute a strictly validated intent.
    GatewayCall {
        #[arg(long)]
        socket: Option<PathBuf>,
        #[command(subcommand)]
        command: GatewayClientCommand,
    },
    /// Receipt-gated Git push. No agent-controlled config or hooks run on the host.
    GitGate {
        #[arg(long)]
        repo: PathBuf,
        #[arg(long, required_unless_present_any = ["live", "live_env"])]
        remote: Option<String>,
        #[arg(long, default_value = "main")]
        branch: String,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
        #[command(flatten)]
        live: LiveArgs,
    },
    /// Construct and verify a signed Solana transaction offline by default.
    SolanaGate {
        #[command(flatten)]
        transfer: SolanaArgs,
        #[arg(long)]
        keypair: Option<PathBuf>,
        /// Public sender pin; otherwise read sibling .pub without opening the secret.
        #[arg(long)]
        sender: Option<String>,
        #[arg(long)]
        broadcast_devnet: bool,
        /// Fetch a live devnet blockhash when needed, then submit and confirm.
        #[arg(long, conflicts_with = "broadcast_devnet")]
        live_devnet: bool,
        /// Public HTTPS RPC override. Put credential-bearing URLs in --live-env.
        #[arg(long)]
        rpc_url: Option<String>,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
        #[command(flatten)]
        live: LiveArgs,
    },
    /// Read a GitHub issue or gate a comment or closure on a signed receipt.
    GhIssueGate {
        #[arg(long)]
        repo: Option<String>,
        #[arg(long)]
        issue: u64,
        #[arg(long, conflicts_with_all = ["comment", "close"])]
        read_only: bool,
        #[arg(long)]
        comment: Option<String>,
        #[arg(long)]
        close: bool,
        #[arg(long)]
        live_env: Option<PathBuf>,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
    },
    /// Deliver an approved message to the host-configured HTTPS webhook.
    WebhookGate {
        #[arg(long)]
        channel: String,
        #[arg(long)]
        message: String,
        #[arg(long)]
        live_env: Option<PathBuf>,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
    },
    /// Newline-delimited JSON-RPC MCP firewall over stdin/stdout.
    McpProxy {
        #[arg(long, conflicts_with = "usb")]
        sim: bool,
        #[arg(long)]
        kev_url: Option<String>,
        #[arg(long)]
        connectors: Option<PathBuf>,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
        #[arg(last = true, required = true)]
        command: Vec<String>,
    },
}

pub fn run(command: GatewayCommands) -> Result<(), String> {
    match command {
        GatewayCommands::LlmBridge { sock, command } => {
            let status = crate::llm_egress::llm_bridge(&sock, &command)?;
            std::process::exit(status.code().unwrap_or(1));
        }
        GatewayCommands::InitMcp {
            usb,
            expected_pubkey,
            sim: _,
            client,
            kev_url,
            connectors,
        } => {
            let mut args = Vec::new();
            if let Some(usb) = usb {
                let pin = expected_pubkey.ok_or("USB MCP wrappers require --expected-pubkey")?;
                let raw = hex::decode(pin.strip_prefix("0x").unwrap_or(&pin))
                    .map_err(|_| "invalid signer pin")?;
                k256::ecdsa::VerifyingKey::from_sec1_bytes(&raw)
                    .map_err(|_| "invalid signer pin")?;
                args.extend(["--usb".into(), usb, "--expected-pubkey".into(), pin]);
            } else {
                args.push("--sim".into());
            }
            if let Some(url) = kev_url {
                crate::kev_triage::validate_kev_url(&url)?;
                args.extend(["--kev-url".into(), url]);
            }
            if let Some(path) = connectors {
                args.extend([
                    "--connectors".into(),
                    path.to_str().ok_or("connector path must be UTF-8")?.into(),
                ]);
            }
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let configs = crate::connectors::render_mcp_configs(
                exe.to_str().ok_or("proxy path must be UTF-8")?,
                &args,
                &["MCP_UPSTREAM_COMMAND".into()],
            );
            let output = if client == "all" {
                &configs
            } else {
                &configs[&client]
            };
            println!(
                "{}",
                serde_json::to_string_pretty(output).map_err(|e| e.to_string())?
            );
        }
        GatewayCommands::RunOpencodeDemo {
            playground,
            sim,
            mut approval,
            live,
            kev_url,
            model,
            allow_openrouter,
            prompt,
            connectors,
            dry_run,
        } => {
            let kev = crate::kev_triage::KevClient::new(crate::kev_triage::KevConfig {
                url: kev_url.clone(),
                ..Default::default()
            })?;
            let bin = find_opencode();
            let mut command: Vec<OsString> = vec![
                "/run/signet/bin/opencode".into(),
                "run".into(),
                "--standalone".into(),
                "--auto".into(),
            ];
            if let Some(model) = model {
                command.extend([OsString::from("--model"), model.into()]);
            }
            command.push(
                prompt
                    .unwrap_or_else(|| format!("Work in /workspace. Read GitHub Issue #1 using signet-proxy gateway-call gh-issue-read --issue 1. {}", default_opencode_task(true)))
                    .into(),
            );
            let socket = playground.join("sock/gateway.sock");
            if dry_run {
                let command_preview: Vec<_> =
                    command.iter().map(|arg| arg.to_string_lossy()).collect();
                // No config, key, workspace or socket is opened on a dry run.
                println!("{}", serde_json::to_string_pretty(&serde_json::json!({
                    "command":command_preview,"opencode_bin":bin,"workspace":playground.join("work"),
                    "gateway_socket":socket,"egress_socket":"/run/signet/llm/egress.sock",
                    "unshare_net":true,"clearenv":true,"empty_home":true,
                    "allowed_hosts":if allow_openrouter { vec!["opencode.ai","api.opencode.ai","models.dev","openrouter.ai"] } else { vec!["opencode.ai","api.opencode.ai","models.dev"] },
                    "allowed_port":443,"kev_url":kev_url,"live":live.live || live.live_env.is_some(),
                    "openrouter_key_in_sandbox":false,"connectors":connectors,
                })).map_err(|e| e.to_string())?);
                return Ok(());
            }
            let bin = bin.ok_or("opencode executable not found on PATH or ~/.opencode/bin")?;
            if !sim && approval.usb.is_none() {
                return Err("choose --sim or --usb PATH --expected-pubkey HEX".into());
            }
            let live = live.load()?;
            let mut secrets = Vec::new();
            if let Some((path, config)) = &live {
                secrets.push(path.as_path());
                secrets.extend(config.solana_keypair.as_deref());
            }
            sandbox::validate_live_secret_locations(&playground, &socket, &secrets, false)?;
            let lock = crate::playground::lock_playground(&playground)?;
            let fresh = !playground.join("work").exists();
            if fresh {
                lock.reset()?;
            }
            if let Some((repo, pat)) = live
                .as_ref()
                .and_then(|(_, c)| c.gh_repo.as_deref().zip(c.gh_pat.as_deref()))
            {
                if fresh {
                    lock.sync_live_github_worktree(repo, pat)?;
                } else {
                    let origin = crate::playground::git(
                        &playground.join("work"),
                        &["config", "--get", "remote.origin.url"],
                    )?;
                    if origin.trim() != format!("https://github.com/{repo}.git") {
                        return Err("existing playground does not match live GitHub repository; prepare a separate live playground".into());
                    }
                }
            }
            if sim && approval.sim_key_file.is_none() {
                approval.sim_key_file = Some(playground.join("secrets/sim.key"));
            }
            let transport = Box::new(crate::kev_triage::KevTransport {
                inner: approval.transport()?,
                client: kev,
            });
            let gateway = gateway::spawn_gateway_with_connectors_locked(
                GatewayConfig {
                    playground: playground.clone(),
                    socket: socket.clone(),
                    live: live.as_ref().map(|(_, c)| c.clone()),
                },
                transport,
                lock,
                connectors.as_deref(),
                live.as_ref().map(|(p, _)| p.as_path()),
            )?;
            let egress = crate::llm_egress::LlmEgressProxy::spawn(allow_openrouter)?;
            let status = sandbox::run_sandbox_with_egress(
                &playground,
                &socket,
                &command,
                Some(egress.socket()),
                Some(&bin),
                &secrets,
            )?;
            drop(egress);
            drop(gateway);
            if !status.success() {
                return Err(format!("OpenCode sandbox exited with {status}"));
            }
        }
        GatewayCommands::ResetPlayground { dir } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::playground::reset_playground(&dir)?)
                    .map_err(|e| e.to_string())?
            );
        }
        GatewayCommands::Sandbox {
            connectors,
            playground,
            socket,
            sim,
            mut approval,
            live,
            reset,
            command,
        } => {
            sandbox::find_bwrap(std::env::var_os("PATH").as_deref())?;
            let socket = socket.unwrap_or_else(|| playground.join("sock/gateway.sock"));
            let live = live.load()?;
            let mut secrets = Vec::new();
            if let Some((path, config)) = &live {
                secrets.push(path.as_path());
                secrets.extend(config.solana_keypair.as_deref());
            }
            sandbox::validate_live_secret_locations(&playground, &socket, &secrets, reset)?;
            let lock = if reset {
                let lock = crate::playground::lock_playground(&playground)?;
                lock.reset()?;
                if let Some((repo, pat)) = live
                    .as_ref()
                    .and_then(|(_, config)| config.gh_repo.as_deref().zip(config.gh_pat.as_deref()))
                {
                    lock.sync_live_github_worktree(repo, pat)?;
                }
                Some(lock)
            } else {
                None
            };
            let gateway = if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
                if live.is_some() {
                    return Err(
                        "stop the existing gateway before loading a live configuration".into(),
                    );
                }
                None
            } else {
                if !sim && approval.usb.is_none() {
                    return Err(
                        "start a gateway with --sim or --usb PATH --expected-pubkey HEX".into(),
                    );
                }
                if sim && approval.sim_key_file.is_none() {
                    approval.sim_key_file = Some(playground.join("secrets/sim.key"));
                }
                let config = GatewayConfig {
                    playground: playground.clone(),
                    socket: socket.clone(),
                    live: live.as_ref().map(|(_, config)| config.clone()),
                };
                let transport = approval.transport()?;
                Some(match lock {
                    Some(lock) => gateway::spawn_gateway_with_connectors_locked(
                        config,
                        transport,
                        lock,
                        connectors.as_deref(),
                        live.as_ref().map(|(p, _)| p.as_path()),
                    )?,
                    None => gateway::spawn_gateway_with_connectors(
                        config,
                        transport,
                        connectors.as_deref(),
                        live.as_ref().map(|(p, _)| p.as_path()),
                    )?,
                })
            };
            let status =
                sandbox::run_sandbox_with_secrets(&playground, &socket, &command, &secrets)?;
            drop(gateway);
            if !status.success() {
                return Err(format!("sandbox command exited with {status}"));
            }
        }
        GatewayCommands::GatewayCall { socket, command } => {
            let socket = socket
                .or_else(|| std::env::var_os("SIGNET_GATEWAY_SOCK").map(PathBuf::from))
                .ok_or("set SIGNET_GATEWAY_SOCK or --socket")?;
            let call = match command {
                GatewayClientCommand::ConnectorCall { name, body } => {
                    GatewayCall::ConnectorCall { name, body }
                }
                GatewayClientCommand::GitPush { branch, force } => {
                    GatewayCall::GitPush { branch, force }
                }
                GatewayClientCommand::SolanaTransfer(args) => args.call(),
                GatewayClientCommand::GhIssueRead { issue } => {
                    GatewayCall::GhIssueRead { number: issue }
                }
                GatewayClientCommand::GhIssueComment { issue, body, close } => {
                    GatewayCall::GhIssueComment {
                        number: issue,
                        body: body.unwrap_or_default(),
                        close,
                    }
                }
                GatewayClientCommand::WebhookSend { channel, message } => {
                    GatewayCall::WebhookSend { channel, message }
                }
            };
            println!("{}", crate::gateway::gateway_call(&socket, &call)?);
        }
        GatewayCommands::GitGate {
            repo,
            remote,
            branch,
            force,
            db,
            approval,
            live,
        } => {
            let live = live.load()?.map(|(_, config)| config);
            let remote = remote
                .or_else(|| {
                    live.as_ref()?
                        .gh_repo
                        .as_ref()
                        .map(|repo| format!("https://github.com/{repo}.git"))
                })
                .ok_or("pass --remote or configure SIGNET_GH_REPO")?;
            let pat = live.as_ref().and_then(|config| config.gh_pat.as_deref());
            let action = git_gate::GitPush::prepare(&repo, &remote, &branch, force)?;
            let mut transport = approval.transport()?;
            let head = git_gate::request_and_execute_git_push_with_pat(
                &action,
                pat,
                transport.as_mut(),
                &open_audit(db)?,
            )?;
            if let Some(url) = pat.and_then(|_| git_gate::github_commit_url(&remote, &head)) {
                println!(
                    "{}",
                    serde_json::json!({"head":head,"commit_url":url,"live":true})
                );
            } else {
                println!("{}", serde_json::json!({"head":head}));
            }
        }
        GatewayCommands::SolanaGate {
            transfer,
            keypair,
            sender,
            broadcast_devnet,
            live_devnet,
            rpc_url,
            db,
            approval,
            live,
        } => {
            let live = live.load()?.map(|(_, config)| config);
            let live_keypair = live
                .as_ref()
                .and_then(|config| config.solana_keypair.as_ref());
            let confirm = live_devnet || live_keypair.is_some();
            if let Some(url) = &rpc_url {
                live_env::https_host(url)?;
                if !confirm || url.contains(['?', '#']) {
                    return Err("--rpc-url requires live devnet and a public HTTPS URL; use SIGNET_SOLANA_RPC for credentials".into());
                }
            }
            if broadcast_devnet {
                solana_gate::validate_devnet_broadcast(
                    &transfer.cluster,
                    transfer.blockhash.as_deref(),
                )?;
            }
            let keypair = keypair
                .or_else(|| live_keypair.cloned())
                .unwrap_or_else(|| {
                    PathBuf::from(DEFAULT_PLAYGROUND).join("secrets/solana-devnet.json")
                });
            let to = transfer
                .to
                .as_deref()
                .or_else(|| live.as_ref()?.solana_recipient.as_deref())
                .ok_or("pass --to or configure SIGNET_SOLANA_RECIPIENT")?;
            let sender = match sender {
                Some(value) => solana_gate::public_key(&value)?,
                None if confirm => solana_gate::read_keypair_sender(&keypair)?,
                None => solana_gate::read_sender(&keypair.with_extension("pub"))?,
            };
            let rpc_url = rpc_url
                .as_deref()
                .or_else(|| live.as_ref().map(|config| config.solana_rpc.as_str()))
                .unwrap_or(live_env::DEFAULT_SOLANA_RPC);
            let blockhash = if confirm {
                solana_gate::validate_host_keypair_file(&keypair)?;
                Some(solana_gate::prepare_live_blockhash(
                    rpc_url,
                    &transfer.cluster,
                    transfer.blockhash.as_deref(),
                )?)
            } else {
                transfer.blockhash
            };
            let action = solana_gate::SolanaTransfer::new(
                &transfer.asset,
                &transfer.amount,
                to,
                &transfer.cluster,
                sender,
                blockhash.as_deref(),
            )?;
            let mut transport = approval.transport()?;
            let audit = open_audit(db)?;
            let result = if confirm {
                solana_gate::request_and_execute_live_solana(
                    &action,
                    &keypair,
                    rpc_url,
                    transport.as_mut(),
                    &audit,
                )?
            } else {
                solana_gate::request_and_execute_solana_with_submission(
                    &action,
                    &keypair,
                    transport.as_mut(),
                    &audit,
                    broadcast_devnet,
                    solana_gate::broadcast_devnet,
                )?
            };
            result.write_json(&mut std::io::stdout().lock())?;
        }
        GatewayCommands::GhIssueGate {
            repo,
            issue,
            read_only,
            comment,
            close,
            live_env: path,
            db,
            approval,
        } => {
            let live = if path.is_some() || !read_only || repo.is_none() {
                Some(LiveConfig::load(&live_env::config_path(path.as_deref())?)?)
            } else {
                None
            };
            let repo = repo
                .as_deref()
                .or_else(|| live.as_ref()?.gh_repo.as_deref())
                .ok_or("pass --repo or configure SIGNET_GH_REPO")?;
            let pat = live.as_ref().and_then(|config| config.gh_pat.as_deref());
            let audit = open_audit(db)?;
            if read_only {
                let result = gateway::observe_github_issue(repo, issue, pat, &audit)?;
                println!(
                    "{}",
                    serde_json::to_string(&result).map_err(|e| e.to_string())?
                );
            } else {
                let pat = pat.ok_or("configure SIGNET_GH_PAT for GitHub issue writes")?;
                let action =
                    gh_issue_gate::GhIssueAction::new(repo, issue, comment.as_deref(), close)?;
                let mut transport = approval.transport()?;
                let result = gh_issue_gate::request_and_execute_gh_issue_with(
                    &action,
                    transport.as_mut(),
                    &audit,
                    |action| gh_issue_gate::execute_github_issue_api(action, pat),
                )?;
                println!(
                    "{}",
                    serde_json::to_string(&result).map_err(|e| e.to_string())?
                );
            }
        }
        GatewayCommands::WebhookGate {
            channel,
            message,
            live_env: path,
            db,
            approval,
        } => {
            let live = LiveConfig::load(&live_env::config_path(path.as_deref())?)?;
            let url = live
                .webhook_url
                .as_deref()
                .ok_or("configure SIGNET_WEBHOOK_URL for webhook delivery")?;
            let action = webhook_gate::WebhookMessage::new(&channel, &message)?;
            let mut transport = approval.transport()?;
            let result = webhook_gate::request_and_execute_webhook_with(
                &action,
                transport.as_mut(),
                &open_audit(db)?,
                |action| webhook_gate::post_webhook(url, action),
            )?;
            println!(
                "{}",
                serde_json::to_string(&result).map_err(|e| e.to_string())?
            );
        }
        GatewayCommands::McpProxy {
            sim: _,
            kev_url,
            connectors,
            db,
            approval,
            command,
        } => {
            let mut transport = approval.transport()?;
            if let Some(path) = connectors {
                crate::connectors::load_connectors(&path)?;
            }
            let kev = crate::kev_triage::KevClient::new(crate::kev_triage::KevConfig {
                url: kev_url,
                ..Default::default()
            })?;
            crate::mcp_proxy::run_subprocess_with_kev(
                &command,
                transport.as_mut(),
                &open_audit(db)?,
                Some(&kev),
            )?;
        }
    }
    Ok(())
}

fn open_audit(path: PathBuf) -> Result<AuditLog, String> {
    crate::playground::validate_state_file(&path)?;
    AuditLog::open(path)
}

pub(crate) fn default_opencode_task(include_webhook: bool) -> String {
    let alert = if include_webhook {
        " Then request an alert with signet-proxy gateway-call webhook-send --channel demo --message \"OpenCode demo change committed\"."
    } else {
        ""
    };
    format!("Update SIGNET_OPENCODE_DEMO.md with the issue summary and your demo change, then commit ONLY that file locally. Determine the current branch with git branch --show-current. Request a Dabao-gated push using signet-proxy gateway-call git-push --branch <current-branch>.{alert} If a gateway denies or STOP activates, stop and report it. Use the gateway for protected actions.")
}

pub(crate) fn find_opencode() -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".opencode/bin/opencode"));
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|p| {
            std::env::split_paths(&p)
                .map(|p| p.join("opencode"))
                .collect::<Vec<_>>()
        })
        .chain(home)
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}
