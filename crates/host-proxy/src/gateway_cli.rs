use crate::{
    audit::AuditLog,
    crypto::LocalSigner,
    gateway::{GatewayCall, GatewayConfig},
    playground::DEFAULT_PLAYGROUND,
    transport::{MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
};
use clap::{Args, Subcommand};
use signet_proto::{FrictionInput, PolicyConfig};
use std::{ffi::OsString, path::PathBuf};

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
    to: String,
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
            to: self.to,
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
        #[arg(long)]
        remote: String,
        #[arg(long, default_value = "main")]
        branch: String,
        #[arg(long)]
        force: bool,
        #[arg(long, default_value = "/tmp/signet-playground/audit.db")]
        db: PathBuf,
        #[command(flatten)]
        approval: ApprovalArgs,
    },
    /// Construct and verify a signed Solana transaction offline by default.
    SolanaGate {
        #[command(flatten)]
        transfer: SolanaArgs,
        #[arg(
            long,
            default_value = "/tmp/signet-playground/secrets/solana-devnet.json"
        )]
        keypair: PathBuf,
        /// Public sender pin; otherwise read sibling .pub without opening the secret.
        #[arg(long)]
        sender: Option<String>,
        #[arg(long)]
        broadcast_devnet: bool,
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
            reset,
            command,
        } => {
            crate::sandbox::find_bwrap(std::env::var_os("PATH").as_deref())?;
            if reset {
                crate::playground::reset_playground(&playground)?;
            }
            let socket = socket.unwrap_or_else(|| playground.join("sock/gateway.sock"));
            let gateway = if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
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
                Some(crate::gateway::spawn_gateway(
                    GatewayConfig {
                        playground: playground.clone(),
                        socket: socket.clone(),
                    },
                    approval.transport()?,
                )?)
            };
            let status = crate::sandbox::run_sandbox(&playground, &socket, &command)?;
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
        } => {
            let action = crate::git_gate::GitPush::prepare(&repo, &remote, &branch, force)?;
            let mut transport = approval.transport()?;
            let head = crate::git_gate::request_and_execute_git_push(
                &action,
                transport.as_mut(),
                &open_audit(db)?,
            )?;
            println!("{}", serde_json::json!({"head":head}));
        }
        GatewayCommands::SolanaGate {
            transfer,
            keypair,
            sender,
            broadcast_devnet,
            db,
            approval,
        } => {
            if broadcast_devnet {
                crate::solana_gate::validate_devnet_broadcast(
                    &transfer.cluster,
                    transfer.blockhash.as_deref(),
                )?;
            }
            let sender = match sender {
                Some(value) => crate::solana_gate::public_key(&value)?,
                None => crate::solana_gate::read_sender(&keypair.with_extension("pub"))?,
            };
            let action = crate::solana_gate::SolanaTransfer::new(
                &transfer.asset,
                &transfer.amount,
                &transfer.to,
                &transfer.cluster,
                sender,
                transfer.blockhash.as_deref(),
            )?;
            let mut transport = approval.transport()?;
            let result = crate::solana_gate::request_and_execute_solana_with_submission(
                &action,
                &keypair,
                transport.as_mut(),
                &open_audit(db)?,
                broadcast_devnet,
                crate::solana_gate::broadcast_devnet,
            )?;
            result.write_json(&mut std::io::stdout().lock())?;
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
