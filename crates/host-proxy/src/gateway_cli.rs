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
    /// Recreate a disposable, offline demo under /tmp (never resets unmarked data).
    ResetPlayground {
        #[arg(long, default_value = DEFAULT_PLAYGROUND)]
        dir: PathBuf,
    },
    /// Run a command with kernel network and filesystem isolation.
    Sandbox {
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
        GatewayCommands::ResetPlayground { dir } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&crate::playground::reset_playground(&dir)?)
                    .map_err(|e| e.to_string())?
            );
        }
        GatewayCommands::Sandbox {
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
                    Some(lock) => gateway::spawn_gateway_locked(config, transport, lock)?,
                    None => gateway::spawn_gateway(config, transport)?,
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
            db,
            approval,
            command,
        } => {
            let mut transport = approval.transport()?;
            crate::mcp_proxy::run_subprocess(&command, transport.as_mut(), &open_audit(db)?)?;
        }
    }
    Ok(())
}

fn open_audit(path: PathBuf) -> Result<AuditLog, String> {
    crate::playground::validate_state_file(&path)?;
    AuditLog::open(path)
}
