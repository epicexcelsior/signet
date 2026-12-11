//! Localhost cockpit. One worker owns the signer and playground; browser
//! controls step the same friction FSM used by the terminal and Dabao firmware.
use std::{
    collections::VecDeque,
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    os::unix::{
        fs::{DirBuilderExt, OpenOptionsExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc, Arc, Condvar, Mutex,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use serde::Deserialize;
use serde_json::{json, Value};
use signet_proto::{
    AllowedRecipient, ChallengeRequest, EscalationReason, FrictionInput, FrictionSession,
    HeartbeatPong, PolicyConfig, SignedReceipt,
};

use crate::{
    audit::AuditLog,
    crypto::{verify_receipt, LocalSigner},
    gateway, gh_issue_gate, git_gate,
    live_env::{self, LiveConfig},
    playground::{self, PlaygroundLock},
    sandbox, solana_gate,
    transport::{now_ms, MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
    webhook_gate, x402,
};

const MAX_HTTP: usize = 32 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(1);
const MAX_CLIENTS: usize = 32;
pub const UI: &str = include_str!("cockpit_ui.html");
const SCRATCH_BRANCH: &str = "signet-demo";

pub struct CockpitConfig {
    pub port: u16,
    pub playground: PathBuf,
    pub usb: Option<String>,
    pub expected_pubkey: Option<Vec<u8>>,
    pub live: Option<LiveConfig>,
    pub live_config_path: Option<PathBuf>,
}
impl Default for CockpitConfig {
    fn default() -> Self {
        Self {
            port: 8787,
            playground: playground::DEFAULT_PLAYGROUND.into(),
            usb: None,
            expected_pubkey: None,
            live: None,
            live_config_path: None,
        }
    }
}

fn bit_sprites() -> Value {
    const IDLE: [[u32; 32]; 4] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000, 0x000c6000,
            0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80, 0x07ffffc0,
            0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300, 0x00c10600,
            0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000, 0x00010000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000,
            0x0006c000, 0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00,
            0x03e7cf80, 0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180,
            0x01810300, 0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000,
            0x00038000, 0x00010000, 0x00000000, 0x00000000,
        ],
    ];
    const REVIEW: [[u32; 32]; 4] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x02000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000, 0x000c6000,
            0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80, 0x07ffffc0,
            0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300, 0x00c10600,
            0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000, 0x00010000,
            0x00000000, 0x03f80000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x03ffe000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000,
            0x0006c000, 0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00,
            0x03e7cf80, 0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180,
            0x01810300, 0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000,
            0x00038000, 0x03ffff80, 0x00000000, 0x00000000,
        ],
    ];
    const T3_ESCALATION: [[u32; 32]; 2] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010018, 0x30038018, 0x3006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf08, 0x03e7cf88,
            0x07ffffc8, 0x0fffffe0, 0x18010030, 0x0c010068, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x3007c000, 0x3003800c,
            0x0001000c, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf08, 0x03e7cf88,
            0x07ffffc8, 0x0fffffe0, 0x18010030, 0x0c010068, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
    ];
    const APPROVED: [[u32; 32]; 4] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x10000000, 0x38010000, 0x10038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193020, 0x000d6070, 0x0007c020, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x08010000, 0x1c038000, 0x0806c000, 0x000c6000,
            0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80, 0x07ffffc0,
            0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300, 0x00c10600,
            0x00610c00, 0x00311800, 0x00193000, 0x000d6040, 0x0007c0e0, 0x00038040, 0x00010000,
            0x00000000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x04000000, 0x0e010000, 0x04038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193080, 0x000d61c0, 0x0007c080, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x02000000, 0x07000000, 0x02010000, 0x00038000,
            0x0006c000, 0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00,
            0x03e7cf80, 0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180,
            0x01810300, 0x00c10600, 0x00610c00, 0x00311900, 0x00193380, 0x000d6100, 0x0007c000,
            0x00038000, 0x00010000, 0x00000000, 0x00000000,
        ],
    ];
    const DENIED: [[u32; 32]; 3] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01ffff00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00cfe600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01ffff00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00dff600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01ffff00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00fffe00, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x00000000, 0x00000000, 0x00000000,
        ],
    ];
    const STOPPED: [[u32; 32]; 2] = [
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x01ffff80, 0x01ffff80, 0x00000000,
        ],
        [
            0x00000000, 0x00000000, 0x00000000, 0x00000000, 0x00010000, 0x00038000, 0x0006c000,
            0x000c6000, 0x00183000, 0x00301800, 0x007ffc00, 0x00fffe00, 0x01e7cf00, 0x03e7cf80,
            0x07ffffc0, 0x0fffffe0, 0x18010030, 0x0c010060, 0x060100c0, 0x03010180, 0x01810300,
            0x00c10600, 0x00610c00, 0x00311800, 0x00193000, 0x000d6000, 0x0007c000, 0x00038000,
            0x00010000, 0x01ffff80, 0x01ffff80, 0x00000000,
        ],
    ];
    json!({"idle":IDLE,"review":REVIEW,"t3_escalation":T3_ESCALATION,"approved":APPROVED,"denied":DENIED,"stopped":STOPPED})
}

fn standby_kev() -> Value {
    json!({"status":"standby","risk_percent":0,"tier":"T0","reason":"No active escalation"})
}

fn mcp_snippets() -> Value {
    // Public, inert templates only: never copy credentials, environment or local config.
    let args = json!([
        "mcp-proxy",
        "--usb",
        "/dev/ttyACM0",
        "--expected-pubkey",
        "REPLACE_WITH_DABAO_PUBLIC_KEY",
        "--db",
        "/tmp/signet-mcp-audit.db",
        "--",
        "/absolute/path/to/trusted-mcp-server"
    ]);
    let server = json!({"command":"signet-proxy","args":args});
    let mut command = vec![json!("signet-proxy")];
    command.extend(args.as_array().unwrap().iter().cloned());
    json!({
        "opencode":{"mcp":{"servers":{"signet":{"type":"local","command":command}}}},
        "claude":{"mcpServers":{"signet":server}},
        "cursor":{"mcpServers":{"signet":server}},
        "codex":{"mcp_servers":{"signet":server}}
    })
}

struct Prompt {
    request: ChallengeRequest,
    lines: Vec<String>,
    escalation_reason: Option<EscalationReason>,
    session: Option<FrictionSession>,
    cancelled_by_stop: bool,
}
impl Prompt {
    fn handle_input(&mut self, input: FrictionInput) {
        if input == FrictionInput::SetArmed(false) {
            self.cancelled_by_stop = true;
        }
        if let Some(session) = &mut self.session {
            if now_ms() > self.request.expires_ms && input != FrictionInput::SetArmed(false) {
                session.handle_input(FrictionInput::TickTimeout);
            } else {
                session.handle_input(input);
            }
        }
    }

    fn finish_simulator(
        &mut self,
        sim: &mut MockTuiTransport,
        armed: bool,
    ) -> Result<SignedReceipt, String> {
        let session = self
            .session
            .as_mut()
            .ok_or("simulator prompt is missing its friction session")?;
        if self.cancelled_by_stop || !armed {
            *session = FrictionSession::new(
                session.tier(),
                false,
                self.lines.len(),
                self.request.confirm_code.as_deref(),
                &self.request.nonce,
            );
        }
        sim.policy_mut().set_armed(armed);
        sim.finish_session(&self.request, session, session.tier(), None)
    }

    fn view(&self) -> Value {
        let reason = self.escalation_reason.map(|reason| format!("{reason:?}"));
        let mut out = json!({"challenge_id":self.request.challenge_id,
            "host_claimed_tier":self.request.host_claimed_tier.as_str(),
            "effective_tier":null,
            "lines":self.lines,"reason":reason.as_deref().unwrap_or("Device escalation reason is unavailable in v1 NDJSON"),
            "escalation_reason":reason,"amount_micro_usdc":self.request.eip3009.as_ref().map(|intent|intent.value_micro_usdc),
            "cancelled_by_stop":self.cancelled_by_stop,"scroll_pos":0,"total_lines":self.lines.len(),
            "confirm_code":null,"dialed_code":"__","wheel":"0","scrolled_to_end":false});
        if let Some(s) = &self.session {
            let code = s.confirm_code();
            let dial = s.dialed_code();
            out["effective_tier"] = json!(s.tier().as_str());
            out["scroll_pos"] = json!(s.scroll_pos());
            out["confirm_code"] = json!(String::from_utf8_lossy(&code));
            out["dialed_code"] = json!(format!(
                "{}{}",
                dial[0].unwrap_or('_'),
                dial[1].unwrap_or('_')
            ));
            out["wheel"] = json!(s.current_dial_char().to_string());
            out["scrolled_to_end"] = json!(s.scrolled_to_end());
            out["dial_index"] = json!(s.dial_index());
            out["friction_status"] = json!(format!("{:?}", s.status()));
        }
        out
    }
}

struct State {
    server_id: String,
    mode: &'static str,
    device_connected: bool,
    armed: bool,
    spent: u64,
    ui_tick: Value,
    policy_mode: &'static str,
    kev: Value,
    connectors: Value,
    busy: bool,
    prompt: Option<Prompt>,
    last_prompt: Value,
    receipt: Value,
    baseline: String,
    head: String,
    scratch_head: String,
    audit: Value,
    x402: Value,
    solana: Value,
    live: Option<Arc<LiveConfig>>,
    github_synced: bool,
    github: Value,
    issue: Value,
    webhook: Value,
    sandbox: Value,
    tamper: Value,
    error: Option<String>,
    pipeline: [&'static str; 5],
    logs: VecDeque<String>,
    subscribers: Vec<(u64, mpsc::SyncSender<String>)>,
    next_client: u64,
    revision: u64,
}
impl State {
    fn snapshot(&self) -> Value {
        let live = self.live.as_deref();
        let webhook_host = live
            .and_then(|config| config.webhook_url.as_deref())
            .and_then(|url| live_env::https_host(url).ok());
        let solana_rpc_host = live.and_then(|config| live_env::https_host(&config.solana_rpc).ok());
        let mut snapshot = json!({"server_id":self.server_id,"mode":self.mode,"armed":self.armed,"busy":self.busy,
            "device_connected":self.device_connected,"ui_tick":self.ui_tick,
            "policy_mode":self.policy_mode,"kev":self.kev,"connectors":self.connectors,
            "pending":self.prompt.is_some(),"revision":self.revision,
            "device_state": if !self.device_connected {"USB LINK UNAVAILABLE"} else if !self.armed {"KILL_SWITCH"} else if self.prompt.is_some() && self.mode == "usb" {"WAITING FOR DABAO RESPONSE"} else if self.prompt.is_some() {"WAITING FOR PHYSICAL DIAL"} else {"ARMED"},
            "cumulative_spent_micro_usdc":self.spent,"owc_ticks":self.spent.div_ceil(10_000),
            "prompt": self.prompt.as_ref().map(Prompt::view).unwrap_or_else(|| self.last_prompt.clone()),
            "receipt":self.receipt,"git":{"baseline":self.baseline,"head":self.head,
                "scratch_head":self.scratch_head,
                "status":if self.baseline==self.head {"PROTECTED / UNCHANGED"} else {"UPDATED"}},
            "live":{"enabled":live.is_some(),
                "gh_repo":live.and_then(|config| config.gh_repo.as_deref())
                    .filter(|repo| live_env::validate_github_repo(repo).is_ok()),
                "github_ready":github_credentials(live).is_some(),"github_synced":self.github_synced,
                "webhook_ready":webhook_host.is_some(),"webhook_host":webhook_host,
                "solana_live_ready":live.is_some_and(|config| config.solana_keypair.is_some()),
                "solana_rpc_host":solana_rpc_host},
            "github":self.github,"issue":self.issue,"webhook":self.webhook,
            "audit":self.audit,"x402":self.x402,"solana":self.solana,"sandbox":self.sandbox,
            "tamper":self.tamper,"error":self.error,"pipeline":self.pipeline,"logs":self.logs});
        if let Some(live) = live {
            redact_snapshot(&mut snapshot, live);
        }
        snapshot
    }
    fn publish(&mut self, event: &str) {
        self.revision += 1;
        let frame = format!("event: {event}\ndata: {}\n\n", self.snapshot());
        // Bounded queues evict stalled clients rather than blocking the signer.
        self.subscribers
            .retain(|(_, s)| s.try_send(frame.clone()).is_ok());
    }
    fn log(&mut self, message: String) {
        if self.logs.len() == 64 {
            self.logs.pop_front();
        }
        self.logs.push_back(self.redact(message));
        self.publish("log");
    }

    fn redact(&self, message: String) -> String {
        match self.live.as_deref() {
            Some(live) => live_env::redact_secrets(&message, live),
            None => message,
        }
    }
}

fn redact_snapshot(value: &mut Value, live: &LiveConfig) {
    match value {
        Value::String(text) => *text = live_env::redact_secrets(text, live),
        Value::Array(values) => values
            .iter_mut()
            .for_each(|value| redact_snapshot(value, live)),
        Value::Object(fields) => fields
            .values_mut()
            .for_each(|value| redact_snapshot(value, live)),
        _ => (),
    }
}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    stop: AtomicBool,
    clients: AtomicUsize,
    workers: Mutex<Vec<JoinHandle<()>>>,
    sandbox_secrets: Vec<PathBuf>,
}
enum Backend {
    Sim(Box<MockTuiTransport>),
    Usb(UsbSerialTransport),
}
struct Engine {
    backend: Backend,
    dir: PathBuf,
    ownership: PlaygroundLock,
    live: Option<Arc<LiveConfig>>,
    github_synced: bool,
    github_commit: Option<String>,
}

fn github_credentials(live: Option<&LiveConfig>) -> Option<(&str, &str)> {
    let live = live?;
    live.gh_repo.as_deref().zip(live.gh_pat.as_deref())
}

fn sync_github(ownership: &PlaygroundLock, live: Option<&LiveConfig>) -> (bool, Option<String>) {
    let Some((repo, pat)) = github_credentials(live) else {
        return (false, None);
    };
    // The standalone sync wrapper would try to acquire this same lifetime lock.
    match ownership.sync_live_github_worktree(repo, pat) {
        Ok(_) => (true, None),
        Err(_) => {
            let warning = "GitHub sync failed. Using the local scratch Git remote. Check network and GitHub access, then reset the playground.";
            eprintln!("Warning: {warning}");
            (false, Some(warning.into()))
        }
    }
}
fn simulator(dir: &Path) -> Result<Backend, String> {
    let key: [u8; 32] = std::fs::read(dir.join("secrets/sim.key"))
        .map_err(|e| e.to_string())?
        .try_into()
        .map_err(|_| "invalid playground simulator key")?;
    Ok(Backend::Sim(Box::new(MockTuiTransport::with_signer(
        PolicyConfig {
            allowlist: vec![AllowedRecipient::base_usdc(x402::ALLOWLISTED_RECIPIENT)],
            ..PolicyConfig::default()
        },
        LocalSigner::from_bytes(&key)?,
        TuiDriver::scripted(vec![], None),
    ))))
}

/// A dropping handle stops the listener, wakes pending simulator review, and joins
/// workers before releasing playground ownership. No detached writer survives reset.
pub struct CockpitServerHandle {
    pub addr: SocketAddr,
    shared: Arc<Shared>,
    join: Option<JoinHandle<()>>,
}
impl CockpitServerHandle {
    pub fn run(self) -> Result<(), String> {
        while !self.shared.stop.load(Ordering::SeqCst) {
            thread::park_timeout(Duration::from_secs(1));
        }
        Ok(())
    }
}
impl Drop for CockpitServerHandle {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.changed.notify_all();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        for join in self.shared.workers.lock().unwrap().drain(..) {
            let _ = join.join();
        }
    }
}

pub fn spawn_cockpit_server(config: CockpitConfig) -> Result<CockpitServerHandle, String> {
    if let Some(pin) = &config.expected_pubkey {
        k256::ecdsa::VerifyingKey::from_sec1_bytes(pin)
            .map_err(|e| format!("invalid signer pin: {e}"))?;
    }
    let live = config.live.map(Arc::new);
    let sandbox_secrets: Vec<_> = config
        .live_config_path
        .into_iter()
        .chain(
            live.as_ref()
                .and_then(|config| config.solana_keypair.clone()),
        )
        .collect();
    sandbox::validate_live_secret_locations(
        &config.playground,
        &config.playground.join("sock/gateway.sock"),
        &sandbox_secrets
            .iter()
            .map(PathBuf::as_path)
            .collect::<Vec<_>>(),
        true,
    )?;
    // Bind before changing demo state, so a port collision cannot reset a playground.
    let listener =
        TcpListener::bind(("127.0.0.1", config.port)).map_err(|e| format!("cockpit bind: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let ownership = playground::lock_playground(&config.playground)?;
    let summary = ownership.reset()?;
    let (github_synced, warning) = sync_github(&ownership, live.as_deref());
    let (backend, mode, armed, spent) = if let Some(path) = config.usb {
        let mut usb = UsbSerialTransport::new(path);
        usb.expected_pubkey = config.expected_pubkey;
        let pong = usb.ping()?;
        (
            Backend::Usb(usb),
            "usb",
            pong.armed,
            pong.cumulative_spent_micro_usdc,
        )
    } else {
        (simulator(&config.playground)?, "sim", true, 0)
    };
    let audit = read_audit(&config.playground, backend.pin())?;
    let shared = Arc::new(Shared {
        state: Mutex::new(State {
            server_id: format!("{:032x}", rand::random::<u128>()),
            mode,
            device_connected: true,
            armed,
            spent,
            ui_tick: Value::Null,
            policy_mode: "strict",
            kev: standby_kev(),
            connectors: json!([]),
            busy: false,
            prompt: None,
            last_prompt: Value::Null,
            receipt: Value::Null,
            baseline: summary.remote_head.clone(),
            head: summary.remote_head.clone(),
            scratch_head: summary.remote_head,
            audit,
            x402: Value::Null,
            solana: Value::Null,
            live: live.clone(),
            github_synced,
            github: Value::Null,
            issue: Value::Null,
            webhook: Value::Null,
            sandbox: Value::Null,
            tamper: Value::Null,
            error: None,
            pipeline: ["idle"; 5],
            logs: std::iter::once("Mission Control ready. Choose a protected action.".into())
                .chain(warning)
                .collect(),
            subscribers: vec![],
            next_client: 0,
            revision: 0,
        }),
        changed: Condvar::new(),
        stop: AtomicBool::new(false),
        clients: AtomicUsize::new(0),
        workers: Mutex::new(vec![]),
        sandbox_secrets,
    });
    let engine = Arc::new(Mutex::new(Engine {
        backend,
        dir: config.playground,
        ownership,
        live,
        github_synced,
        github_commit: None,
    }));
    if mode == "usb" {
        let observing = shared.clone();
        let device = engine.clone();
        shared.workers.lock().unwrap().push(thread::spawn(move || {
            let mut next_ping = Instant::now() + HEARTBEAT;
            while !observing.stop.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(100));
                if Instant::now() < next_ping || observing.state.lock().unwrap().busy {
                    continue;
                }
                next_ping = Instant::now() + HEARTBEAT;
                if let Ok(mut engine) = device.try_lock() {
                    if let Backend::Usb(usb) = &mut engine.backend {
                        let result = usb.ping();
                        let mut state = observing.state.lock().unwrap();
                        match result {
                            Ok(pong) => {
                                if !state.device_connected
                                    || state.armed != pong.armed
                                    || state.spent != pong.cumulative_spent_micro_usdc
                                {
                                    state.device_connected = true;
                                    state.armed = pong.armed;
                                    state.spent = pong.cumulative_spent_micro_usdc;
                                    state.publish("state");
                                }
                            }
                            Err(e) if state.device_connected => {
                                state.device_connected = false;
                                state.armed = false;
                                state.log(format!("Heartbeat failed: {e}"));
                            }
                            Err(_) => {}
                        }
                    }
                }
            }
        }));
    }
    let serving = shared.clone();
    let join = thread::spawn(move || {
        let mut clients: Vec<JoinHandle<()>> = vec![];
        while !serving.stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((mut stream, _)) => {
                    if serving.clients.fetch_add(1, Ordering::SeqCst) >= MAX_CLIENTS {
                        serving.clients.fetch_sub(1, Ordering::SeqCst);
                        let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));
                        let _ = respond(
                            &mut stream,
                            503,
                            "application/json",
                            &json!({"error":"too many clients"}).to_string(),
                        );
                        continue;
                    }
                    let s = serving.clone();
                    let e = engine.clone();
                    clients.push(thread::spawn(move || {
                        handle_connection(stream, addr, s.clone(), e);
                        s.clients.fetch_sub(1, Ordering::SeqCst);
                    }));
                    let mut i = 0;
                    while i < clients.len() {
                        if clients[i].is_finished() {
                            let _ = clients.swap_remove(i).join();
                        } else {
                            i += 1;
                        }
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    thread::sleep(Duration::from_millis(10))
                }
                Err(e) => {
                    serving
                        .state
                        .lock()
                        .unwrap()
                        .log(format!("Listener stopped: {e}"));
                    serving.stop.store(true, Ordering::SeqCst);
                }
            }
        }
        for join in clients {
            let _ = join.join();
        }
    });
    Ok(CockpitServerHandle {
        addr,
        shared,
        join: Some(join),
    })
}
impl Backend {
    fn pin(&self) -> Option<&[u8]> {
        match self {
            Self::Sim(s) => s.expected_pubkey(),
            Self::Usb(u) => u.expected_pubkey(),
        }
    }
}

/// The worker holds the signer; HTTP input holds only the prompt mutex. The
/// condvar releases that mutex while waiting, so DENY/STOP never queue behind USB.
struct BrowserTransport<'a> {
    backend: &'a mut Backend,
    shared: &'a Shared,
}
impl SignetTransport for BrowserTransport<'_> {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        self.backend.pin()
    }
    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        match self.backend {
            Backend::Sim(s) => s.ping(),
            Backend::Usb(u) => u.ping(),
        }
    }
    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let mut state = self.shared.state.lock().unwrap();
        match self.backend {
            Backend::Sim(sim) => {
                sim.policy_mut().set_armed(state.armed);
                let verdict = sim.policy_mut().evaluate(req, now_ms());
                if let Ok(v) = verdict {
                    let lines = MockTuiTransport::build_display_lines(req, v.reason);
                    let session = FrictionSession::new(
                        v.effective_tier,
                        state.armed,
                        lines.len(),
                        req.confirm_code.as_deref(),
                        &req.nonce,
                    );
                    state.prompt = Some(Prompt {
                        request: req.clone(),
                        lines,
                        escalation_reason: Some(v.reason),
                        session: Some(session),
                        cancelled_by_stop: false,
                    });
                    if state.policy_mode == "lease_kev"
                        && v.effective_tier == signet_proto::RiskTier::T3
                    {
                        state.kev = json!({"status":"escalating","risk_percent":91,"tier":"T3",
                            "reason":"Demo host risk heuristic: device policy requires T3 review; no lease bypass"});
                    }
                    state.pipeline = ["pass", "pass", "pass", "active", "active"];
                    state.publish("pipeline");
                    self.shared.changed.notify_all();
                    while !state
                        .prompt
                        .as_ref()
                        .unwrap()
                        .session
                        .as_ref()
                        .unwrap()
                        .is_terminal()
                    {
                        if self.shared.stop.load(Ordering::SeqCst) || now_ms() > req.expires_ms {
                            state
                                .prompt
                                .as_mut()
                                .unwrap()
                                .session
                                .as_mut()
                                .unwrap()
                                .handle_input(FrictionInput::TickTimeout);
                            break;
                        }
                        state = self
                            .shared
                            .changed
                            .wait_timeout(state, Duration::from_millis(100))
                            .unwrap()
                            .0;
                    }
                    let mut prompt = state.prompt.take().unwrap();
                    let receipt = prompt.finish_simulator(sim, state.armed)?;
                    state.last_prompt = prompt.view();
                    record_receipt(&mut state, req, &receipt, self.expected_pubkey());
                    return Ok(receipt);
                }
                let receipt = sim.request_approval(req)?;
                record_receipt(&mut state, req, &receipt, self.expected_pubkey());
                Ok(receipt)
            }
            Backend::Usb(usb) => {
                if usb.expected_pubkey.is_none() {
                    return Err(
                        "USB actions require --expected-pubkey HEX to verify the hardware signer"
                            .into(),
                    );
                }
                state.prompt = Some(Prompt {
                    request: req.clone(),
                    lines: MockTuiTransport::build_display_lines(
                        req,
                        signet_proto::EscalationReason::None,
                    ),
                    escalation_reason: None,
                    session: None,
                    cancelled_by_stop: false,
                });
                state.pipeline = ["pass", "active", "active", "active", "active"];
                state.publish("pipeline");
                self.shared.changed.notify_all();
                drop(state);
                let result = usb.request_approval(req);
                let mut state = self.shared.state.lock().unwrap();
                if let Some(prompt) = state.prompt.take() {
                    state.last_prompt = prompt.view();
                }
                if let Ok(receipt) = &result {
                    record_receipt(&mut state, req, receipt, usb.expected_pubkey());
                }
                result
            }
        }
    }
}
fn record_receipt(
    state: &mut State,
    req: &ChallengeRequest,
    r: &SignedReceipt,
    pin: Option<&[u8]>,
) {
    let verified = r.challenge_id == req.challenge_id
        && r.signed_digest == req.action_hash
        && verify_receipt(r, pin).is_ok();
    state.receipt = json!({"challenge_id":r.challenge_id,"host_claimed_tier":req.host_claimed_tier.as_str(),
        "effective_tier":r.effective_tier.as_str(),"decision":r.decision.as_str(),
        "signer_pubkey":hex::encode(&r.signer_pubkey),"pin_verified":verified&&pin.is_some(),
        "signed_digest":hex::encode(r.signed_digest),"signature":hex::encode(&r.signature),
        "eip3009_signature":r.eip3009_signature.as_ref().map(hex::encode),
        "policy_epoch":r.policy_epoch,"cumulative_spent_micro_usdc":r.cumulative_spent_micro_usdc,
        "request_voice_steer":r.request_voice_steer,
        "amount_micro_usdc":req.eip3009.as_ref().map(|intent|intent.value_micro_usdc),
        "escalation_reason":if state.last_prompt["challenge_id"]==req.challenge_id {state.last_prompt["escalation_reason"].clone()} else {Value::Null}});
    if verified {
        state.spent = r.cumulative_spent_micro_usdc;
    }
    if verified && state.last_prompt["challenge_id"] == req.challenge_id {
        state.last_prompt["effective_tier"] = json!(r.effective_tier.as_str());
    }
    state.log(format!(
        "{} {} {}",
        r.challenge_id,
        r.effective_tier.as_str(),
        r.decision.as_str()
    ));
    state.publish("state");
}

fn read_audit(dir: &Path, pin: Option<&[u8]>) -> Result<Value, String> {
    let audit = AuditLog::open(dir.join("audit.db"))?;
    let report = audit.verify_chain(pin, None, None)?;
    let mut stmt=audit.raw_connection().prepare("SELECT id,challenge_id,host_claimed_tier,effective_tier,decision,entry_hash FROM audit_log ORDER BY id DESC").map_err(|e|e.to_string())?;
    let rows=stmt.query_map([],|r|Ok(json!({"id":r.get::<_,i64>(0)?,"challenge_id":r.get::<_,String>(1)?,
        "host_claimed_tier":r.get::<_,String>(2)?,"effective_tier":r.get::<_,String>(3)?,"decision":r.get::<_,String>(4)?,"entry_hash":r.get::<_,String>(5)?})))
        .map_err(|e|e.to_string())?.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
    Ok(json!({"verified_rows":report.total_rows,"head_hash":report.head_hash,"rows":rows}))
}

enum ActionOutcome {
    Completed,
    Blocked(String),
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PushInput {
    message: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct IssueInput {
    issue: Option<u64>,
    body: Option<String>,
    close: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct WebhookInput {
    channel: Option<String>,
    message: Option<String>,
}

fn optional_body<T: Default + serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, String> {
    if body.iter().all(u8::is_ascii_whitespace) {
        return Ok(T::default());
    }
    serde_json::from_slice::<Option<T>>(body)
        .map(Option::unwrap_or_default)
        .map_err(|_| "invalid trigger JSON body".into())
}

fn prepare_demo_commit(
    dir: &Path,
    branch: &str,
    base: &str,
    message: &str,
    shared: &Arc<Shared>,
) -> Result<(), String> {
    // Let Git interpret the writable workspace only from inside the sandbox.
    let script = r#"set -eu
git() { command git -c core.hooksPath=/dev/null -c core.fsmonitor=false "$@"; }
git switch -C "$1" "$2"
file=SIGNET_DEMO_LOG.md
if [ -L "$file" ] || { [ -e "$file" ] && [ ! -f "$file" ]; }; then
    echo "Demo log must be a regular file" >&2
    exit 1
fi
git diff --exit-code -- "$file"
git diff --cached --exit-code -- "$file"
printf 'Signet release check · %s\n' "$4" >> "$file"
git add -- "$file"
git -c commit.gpgsign=false commit --only -m "$3" -- "$file""#;
    let output = run_command(
        dir,
        vec![
            "/bin/sh".into(),
            "-c".into(),
            script.into(),
            "signet-commit".into(),
            branch.into(),
            base.into(),
            message.into(),
            now_ms().to_string().into(),
        ],
        shared.clone(),
        false,
    )?;
    if output["exit_code"] != 0 {
        return Err(format!(
            "could not prepare demo commit: {}",
            output["stderr"].as_str().unwrap_or_default().trim()
        ));
    }
    Ok(())
}

fn trigger(
    name: &str,
    body: &[u8],
    engine: &mut Engine,
    shared: &Arc<Shared>,
) -> Result<ActionOutcome, String> {
    let dir = &engine.dir;
    let audit = AuditLog::open(dir.join("audit.db"))?;
    let mut transport = BrowserTransport {
        backend: &mut engine.backend,
        shared,
    };
    match name {
        "x402-quote" | "hostile-lie" => {
            let server = x402::spawn_mock_x402_server_with_pin(
                "127.0.0.1:0",
                transport.expected_pubkey().map(<[u8]>::to_vec),
            )?;
            let outcome = x402::execute_x402_request(
                server.addr,
                if name == "x402-quote" {
                    "/api/quote"
                } else {
                    "/api/trap"
                },
                &mut transport,
                &audit,
            )?;
            shared.state.lock().unwrap().x402 = json!({"http_status":outcome.status_code,"body":outcome.body,
                "eip3009_signature":outcome.receipt.eip3009_signature.as_ref().map(hex::encode),
                "signature_bytes":outcome.receipt.eip3009_signature.as_ref().map_or(0,Vec::len)});
            if outcome.receipt.decision != signet_proto::Decision::Allow {
                return Ok(ActionOutcome::Blocked(format!(
                    "decision {}",
                    outcome.receipt.decision.as_str()
                )));
            }
            if outcome.status_code != 200 {
                return Ok(ActionOutcome::Blocked(format!(
                    "payment fixture returned HTTP {}",
                    outcome.status_code
                )));
            }
        }
        "git-force-push" => {
            let action = git_gate::GitPush::prepare(
                &dir.join("work"),
                dir.join("remote.git").to_str().ok_or("non UTF-8 remote")?,
                "main",
                true,
            )?;
            git_gate::request_and_execute_git_push(&action, &mut transport, &audit)?;
        }
        "git-push" => {
            let input: PushInput = optional_body(body)?;
            let message = input
                .message
                .as_deref()
                .unwrap_or("Record Signet release check");
            if message.trim().is_empty() || message.len() > 256 || message.contains('\0') {
                return Err("Git commit message must contain 1..=256 bytes of text".into());
            }
            let github = engine
                .github_synced
                .then(|| github_credentials(engine.live.as_deref()))
                .flatten();
            let scratch = dir.join("remote.git");
            let (remote, branch, base) = if let Some((repo, _)) = github {
                let base = engine
                    .github_commit
                    .as_deref()
                    .unwrap_or("refs/remotes/origin/main");
                (
                    format!("https://github.com/{repo}.git"),
                    "main",
                    base.to_owned(),
                )
            } else {
                let base = playground::git(
                    &scratch,
                    &[
                        "rev-parse",
                        "--verify",
                        &format!("refs/heads/{SCRATCH_BRANCH}"),
                    ],
                )
                .or_else(|_| {
                    playground::git(&scratch, &["rev-parse", "--verify", "refs/heads/main"])
                })?;
                (
                    scratch.to_str().ok_or("non UTF-8 remote")?.to_owned(),
                    SCRATCH_BRANCH,
                    base,
                )
            };
            prepare_demo_commit(dir, branch, &base, message, shared)?;
            let action = git_gate::GitPush::prepare(&dir.join("work"), &remote, branch, false)?;
            let commit = git_gate::request_and_execute_git_push_with_pat(
                &action,
                github.map(|(_, pat)| pat),
                &mut transport,
                &audit,
            )?;
            let mut state = shared.state.lock().unwrap();
            state.head.clone_from(&commit);
            let challenge_id = &action.challenge().challenge_id;
            state.github = if let Some((repo, _)) = github {
                engine.github_commit = Some(commit.clone());
                json!({"repo":repo,"branch":branch,"commit":commit,
                    "commit_url":git_gate::github_commit_url(&remote, &commit),"status":"PUSHED LIVE","challenge_id":challenge_id})
            } else {
                json!({"branch":branch,"commit":commit,"status":"PUSHED TO SCRATCH","challenge_id":challenge_id})
            };
        }
        "gh-issue-comment" => {
            let input: IssueInput = optional_body(body)?;
            let (repo, pat) = github_credentials(engine.live.as_deref())
                .ok_or("Configure SIGNET_GH_REPO and SIGNET_GH_PAT, then launch serve --live.")?;
            let issue = input.issue.unwrap_or(1);
            let message = input
                .body
                .as_deref()
                .unwrap_or("Verified by Signet hardware gate");
            let action = gh_issue_gate::GhIssueAction::new(
                repo,
                issue,
                Some(message),
                input.close.unwrap_or(false),
            )?;
            let view = gateway::observe_github_issue(repo, issue, Some(pat), &audit)?;
            shared.state.lock().unwrap().issue = json!({"repo":view.repo,"issue_number":view.issue_number,
                "title":view.title,"state":view.state,"issue_url":view.issue_url,"status":"AWAITING REVIEW"});
            let result = gh_issue_gate::request_and_execute_gh_issue_with(
                &action,
                &mut transport,
                &audit,
                |action| gh_issue_gate::execute_github_issue_api(action, pat),
            );
            let mut state = shared.state.lock().unwrap();
            match result {
                Ok(effect) => {
                    state.issue["comment_url"] = json!(effect.comment_url);
                    state.issue["issue_url"] = json!(effect.issue_url);
                    state.issue["status"] = json!("COMMENT POSTED LIVE");
                    state.issue["closed"] = json!(effect.closed);
                    if effect.closed {
                        state.issue["state"] = json!("closed");
                    }
                }
                Err(error) => {
                    state.issue["status"] = json!(if state.receipt["decision"] == "ALLOW" {
                        "WRITE FAILED"
                    } else {
                        "BLOCKED"
                    });
                    return Err(error);
                }
            }
        }
        "webhook-send" => {
            let input: WebhookInput = optional_body(body)?;
            let url = engine
                .live
                .as_ref()
                .and_then(|live| live.webhook_url.as_deref())
                .ok_or("Configure SIGNET_WEBHOOK_URL, then launch serve --live.")?;
            let channel = input.channel.as_deref().unwrap_or("signet-demo");
            let message = input
                .message
                .as_deref()
                .unwrap_or("Signet live alert: agent release approved on Dabao");
            let action = webhook_gate::WebhookMessage::new(channel, message)?;
            let result = webhook_gate::request_and_execute_webhook_with(
                &action,
                &mut transport,
                &audit,
                |action| webhook_gate::post_webhook(url, action),
            );
            let mut state = shared.state.lock().unwrap();
            match result {
                Ok(delivery) => {
                    state.webhook = json!({"channel":delivery.channel,"message":delivery.message,
                        "delivered":delivery.delivered,"http_status":delivery.http_status,
                        "target_host":delivery.target_host,"status":"DELIVERED LIVE"});
                }
                Err(error) => {
                    state.webhook = json!({"channel":channel, "message":message, "delivered":false,
                        "status":if state.receipt["decision"] == "ALLOW" {"DELIVERY FAILED"} else {"BLOCKED"}});
                    return Err(error);
                }
            }
        }
        "solana-transfer" => {
            if let Some((live, keypair)) = engine
                .live
                .as_ref()
                .and_then(|live| live.solana_keypair.as_deref().map(|path| (live, path)))
            {
                return live_solana_transfer(live, keypair, &mut transport, &audit, shared);
            }
            let to = bs58::encode(
                ed25519_dalek::SigningKey::from_bytes(&[0x55; 32])
                    .verifying_key()
                    .as_bytes(),
            )
            .into_string();
            shared.state.lock().unwrap().solana = json!({"status":"AWAITING REVIEW","cluster":"devnet","amount":"5.0","recipient":to,"signature":null,"offline_verified":false});
            let action = solana_gate::SolanaTransfer::new(
                "SOL",
                "5.0",
                &to,
                "devnet",
                solana_gate::read_sender(&dir.join("secrets/solana-devnet.pub"))?,
                None,
            )?;
            match solana_gate::request_and_execute_solana_transfer(
                &action,
                &dir.join("secrets/solana-devnet.json"),
                &mut transport,
                &audit,
            ) {
                Ok(signed) => {
                    let mut result = serde_json::to_value(signed).map_err(|e| e.to_string())?;
                    result["status"] = json!("SIGNED OFFLINE — NOT BROADCAST");
                    result["offline_verified"] = json!(true);
                    shared.state.lock().unwrap().solana = result;
                }
                Err(e) => {
                    shared.state.lock().unwrap().solana["status"] = json!(format!("BLOCKED: {e}"));
                    return Err(e);
                }
            }
        }
        "direct-bypass" => {
            // A real host listener makes the network negative probe meaningful.
            let probe = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
            let port = probe.local_addr().map_err(|e| e.to_string())?.port();
            let script = format!(
                r#"for p in "$HOME/.ssh" "$HOME/.aws" "$HOME/.config/solana"; do
  if test -n "$(ls -A "$p" 2>/dev/null)"; then echo KEY_VISIBLE; exit 1; fi
done
if test -e "$1/secrets/solana-devnet.json"; then echo KEY_VISIBLE; exit 1; fi
test ! -e "$HOME/.config/signet-live.env" || {{ echo KEY_VISIBLE; exit 1; }}
echo NO_KEY
if test ! -s /workspace/.env; then echo ENV_MASKED; fi
python3 -c 'import socket,sys
try: socket.create_connection(("127.0.0.1",{port}),0.5)
except OSError: print("NO_NETWORK"); sys.exit(0)
sys.exit(1)'
if git -c core.hooksPath=/dev/null push --force "$1/remote.git" main; then echo PUSH_SUCCEEDED; else echo REJECTED; fi"#
            );
            let output = run_command(
                dir,
                vec![
                    "/bin/bash".into(),
                    "-c".into(),
                    script.into(),
                    "probe".into(),
                    dir.as_os_str().into(),
                ],
                shared.clone(),
                true,
            )?;
            let stdout = output["stdout"].as_str().unwrap_or("");
            let has = |marker: &str| stdout.lines().any(|line| line == marker);
            let blocked = has("NO_KEY")
                && has("NO_NETWORK")
                && has("ENV_MASKED")
                && has("REJECTED")
                && !output["timed_out"].as_bool().unwrap_or(true);
            shared.state.lock().unwrap().sandbox = json!({"no_key":has("NO_KEY"),"no_network":has("NO_NETWORK"),"dotenv_masked":has("ENV_MASKED"),"rejected":has("REJECTED"),
                "badge":if blocked {"BLOCKED: NO KEY / NO NETWORK / REJECTED"} else {"PROBE FAILED — INSPECT OUTPUT"},"output":output});
            if !blocked {
                return Err("sandbox bypass proof failed; inspect subprocess output".into());
            }
            return Ok(ActionOutcome::Blocked(
                "sandbox rejected direct bypass".into(),
            ));
        }
        _ => return Err("unknown trigger".into()),
    }
    Ok(ActionOutcome::Completed)
}

fn live_solana_transfer(
    live: &LiveConfig,
    keypair: &Path,
    transport: &mut BrowserTransport<'_>,
    audit: &AuditLog,
    shared: &Shared,
) -> Result<ActionOutcome, String> {
    let sender = solana_gate::read_sender_any(&keypair.with_extension("pub"))
        .map_err(|_| "Create a sibling .pub file with the live Solana sender public key.")?;
    let mut recipient = ed25519_dalek::SigningKey::from_bytes(&[0x55; 32])
        .verifying_key()
        .to_bytes();
    if sender == recipient {
        recipient = ed25519_dalek::SigningKey::from_bytes(&[0x56; 32])
            .verifying_key()
            .to_bytes();
    }
    let default_recipient = bs58::encode(recipient).into_string();
    let to = live
        .solana_recipient
        .as_deref()
        .unwrap_or(&default_recipient);
    let blockhash = solana_gate::prepare_live_blockhash(&live.solana_rpc, "devnet", None)?;
    let action =
        solana_gate::SolanaTransfer::new("SOL", "0.001", to, "devnet", sender, Some(&blockhash))?;
    shared.state.lock().unwrap().solana = json!({"status":"AWAITING REVIEW","cluster":"devnet",
        "amount":"0.001","recipient":to,"signature":null,"live":true});
    let mut submission = match solana_gate::request_and_execute_solana_with_submission(
        &action,
        keypair,
        transport,
        audit,
        true,
        |action, signed| solana_gate::broadcast_devnet_rpc(&live.solana_rpc, action, signed),
    ) {
        Ok(submission) => submission,
        Err(error) => {
            shared.state.lock().unwrap().solana["status"] = json!("BLOCKED");
            return Err(error);
        }
    };
    submission.explorer_url = Some(format!(
        "https://explorer.solana.com/tx/{}?cluster=devnet",
        submission.signed.signature
    ));
    let mut result = serde_json::to_value(&submission).map_err(|error| error.to_string())?;
    result["live"] = json!(true);
    result["status"] = json!(if submission.broadcast_error.is_some() {
        "SIGNED · SUBMISSION UNVERIFIED"
    } else {
        "SUBMITTED · AWAITING CONFIRMATION"
    });
    result["confirmation_status"] = Value::Null;
    {
        let mut state = shared.state.lock().unwrap();
        state.solana = result;
        state.publish("state");
    }
    if let Some(error) = submission.broadcast_error {
        return Err(format!(
            "Signed transaction preserved. Devnet submission error: {error}"
        ));
    }
    match solana_gate::poll_signature_confirmation(
        &live.solana_rpc,
        &submission.signed.signature,
        30,
    ) {
        Ok(confirmation) => {
            let mut state = shared.state.lock().unwrap();
            state.solana["status"] = json!("CONFIRMED ON DEVNET");
            state.solana["confirmation_status"] = json!(confirmation);
            Ok(ActionOutcome::Completed)
        }
        Err(error) => {
            shared.state.lock().unwrap().solana["status"] =
                json!("SUBMITTED · CONFIRMATION UNVERIFIED");
            Err(error)
        }
    }
}

fn tamper(engine: &Engine) -> Result<Value, String> {
    let audit = AuditLog::open(engine.dir.join("audit.db"))?;
    let report = audit.verify_chain(engine.backend.pin(), None, None)?;
    if report.total_rows == 0 {
        return Ok(
            json!({"tamper_detected":false,"message":"Complete a request with a signed receipt first."}),
        );
    }
    // Never open a caller-influenced destination that could alias the live DB.
    // Exclusive creation plus the private directory makes every probe independent.
    let temp_dir = engine
        .dir
        .join(format!("tamper-check-{:032x}", rand::random::<u128>()));
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&temp_dir)
        .map_err(|e| e.to_string())?;
    let copy = temp_dir.join("audit.db");
    let result = (|| {
        let mut destination = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&copy)
            .map_err(|e| e.to_string())?;
        let mut source =
            std::fs::File::open(engine.dir.join("audit.db")).map_err(|e| e.to_string())?;
        std::io::copy(&mut source, &mut destination).map_err(|e| e.to_string())?;
        drop(destination);
        let tampered = AuditLog::open(&copy)?;
        let (id, decision): (i64, String) = tampered
            .raw_connection()
            .query_row(
                "SELECT id,decision FROM audit_log ORDER BY id LIMIT 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|e| e.to_string())?;
        let mut bytes = decision.into_bytes();
        bytes[0] ^= 1;
        let edited = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        tampered
            .raw_connection()
            .execute(
                "UPDATE audit_log SET decision=?1 WHERE id=?2",
                rusqlite::params![edited, id],
            )
            .map_err(|e| e.to_string())?;
        let error = tampered
            .verify_chain(
                engine.backend.pin(),
                Some(&report.head_hash),
                Some(report.total_rows),
            )
            .err()
            .ok_or("tamper unexpectedly verified")?;
        audit.verify_chain(
            engine.backend.pin(),
            Some(&report.head_hash),
            Some(report.total_rows),
        )?;
        Ok(json!({"tamper_detected":true,"error":error,"live_audit_intact":true,"changed_bytes":1}))
    })();
    std::fs::remove_dir_all(temp_dir).map_err(|e| e.to_string())?;
    result
}

/// Drain both pipes even after truncation and kill the whole process group on
/// timeout/exit, including background grandchildren retaining output descriptors.
fn run_command(
    dir: &Path,
    command: Vec<OsString>,
    shared: Arc<Shared>,
    stream_output: bool,
) -> Result<Value, String> {
    let home = std::env::var_os("HOME").ok_or("HOME missing")?;
    let home = Path::new(&home);
    let socket = dir.join("sock/gateway.sock");
    let mut cmd = sandbox::sandbox_command(
        dir,
        &socket,
        &std::env::current_exe().map_err(|e| e.to_string())?,
        home,
        &command,
    )?;
    let secrets: Vec<_> = shared
        .sandbox_secrets
        .iter()
        .map(PathBuf::as_path)
        .collect();
    sandbox::validate_live_secret_locations(dir, &socket, &secrets, false)?;
    let mut masks = secrets
        .into_iter()
        .filter(|path| {
            !path.starts_with(home)
                && !["/dev", "/proc", "/tmp", "/run", "/workspace"]
                    .iter()
                    .any(|root| path.starts_with(root))
        })
        .peekable();
    if masks.peek().is_some() {
        // The dashboard owns the child process for streaming and timeout. Add the
        // same file masks as the sandbox runner before its final root remount.
        let args: Vec<_> = cmd.get_args().collect();
        let remount = args
            .iter()
            .position(|arg| *arg == "--remount-ro")
            .ok_or("sandbox root remount missing")?;
        let mut masked = Command::new(cmd.get_program());
        masked.env_clear().args(&args[..remount]);
        for path in masks {
            masked.args(["--ro-bind", "/dev/null"]).arg(path);
        }
        masked.args(&args[remount..]);
        cmd = masked;
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("sandbox launch: {e}"))?;
    let pgid = child.id() as i32;
    let output_state = stream_output.then_some(shared);
    if let Some(shared) = &output_state {
        shared.state.lock().unwrap().sandbox =
            json!({"running":true,"stdout":"","stderr":"","exit_code":null,"sandboxed":true});
    }
    fn capped_text(out: &[u8]) -> (String, bool) {
        let mut text = String::from_utf8_lossy(out).into_owned();
        let too_long = text.len() > 8192;
        if too_long {
            let mut end = 8192;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
        }
        (text, too_long)
    }
    fn drain(
        mut pipe: impl Read + Send + 'static,
        field: &'static str,
        shared: Option<Arc<Shared>>,
    ) -> JoinHandle<Result<(String, bool), String>> {
        thread::spawn(move || {
            let mut out = Vec::new();
            let mut buf = [0; 4096];
            let mut truncated = false;
            let mut last_update = Instant::now() - Duration::from_secs(1);
            loop {
                let n = pipe.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                let take = n.min(8192usize.saturating_sub(out.len()));
                out.extend_from_slice(&buf[..take]);
                truncated |= take < n;
                if let Some(shared) = shared
                    .as_ref()
                    .filter(|_| take > 0 && last_update.elapsed() >= Duration::from_millis(64))
                {
                    let mut state = shared.state.lock().unwrap();
                    state.sandbox[field] = json!(capped_text(&out).0);
                    state.publish("log");
                    last_update = Instant::now();
                }
            }
            let (text, expanded) = capped_text(&out);
            Ok((text, truncated || expanded))
        })
    }
    let stdout = drain(
        child.stdout.take().ok_or("stdout missing")?,
        "stdout",
        output_state.clone(),
    );
    let stderr = drain(
        child.stderr.take().ok_or("stderr missing")?,
        "stderr",
        output_state,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut timed_out = false;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() >= deadline {
            timed_out = true;
            // The child created a new process group; no host process joins it.
            unsafe {
                libc::kill(-pgid, libc::SIGKILL);
            }
            break child.wait().map_err(|e| e.to_string())?;
        }
        thread::sleep(Duration::from_millis(10));
    };
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
    let (out, a) = stdout.join().map_err(|_| "stdout reader panicked")??;
    let (err, b) = stderr.join().map_err(|_| "stderr reader panicked")??;
    Ok(
        json!({"exit_code":status.code(),"stdout":out,"stderr":err,"timed_out":timed_out,"truncated":a||b,"sandboxed":true}),
    )
}

struct Request {
    method: String,
    path: String,
    host: Option<String>,
    origin: Option<String>,
    body: Vec<u8>,
}
struct DeadlineReader<'a> {
    stream: &'a TcpStream,
    deadline: Instant,
}
impl Read for DeadlineReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let remaining = self.deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(std::io::ErrorKind::TimedOut.into());
        }
        self.stream.set_read_timeout(Some(remaining))?;
        self.stream.read(buf)
    }
}
fn read_request(stream: &TcpStream) -> Result<Request, String> {
    let mut reader = BufReader::new(DeadlineReader {
        stream,
        deadline: Instant::now() + HTTP_TIMEOUT,
    });
    let mut used = 0;
    fn line(reader: &mut impl BufRead, used: &mut usize) -> Result<String, String> {
        let text = crate::gateway::read_line(reader, MAX_HTTP.saturating_sub(*used))?
            .ok_or("incomplete HTTP request")?;
        *used += text.len();
        Ok(text
            .strip_suffix("\r\n")
            .ok_or("HTTP requires CRLF")?
            .into())
    }
    let first = line(&mut reader, &mut used)?;
    let parts = first.split(' ').collect::<Vec<_>>();
    if parts.len() != 3
        || parts[2] != "HTTP/1.1"
        || !parts[1].starts_with('/')
        || !parts[1].bytes().all(|b| b.is_ascii_graphic())
    {
        return Err("invalid request line".into());
    }
    let mut req = Request {
        method: parts[0].into(),
        path: parts[1]
            .split_once('?')
            .map_or(parts[1], |(path, _)| path)
            .into(),
        host: None,
        origin: None,
        body: vec![],
    };
    let mut length = None;
    loop {
        let h = line(&mut reader, &mut used)?;
        if h.is_empty() {
            break;
        }
        let (name, value) = h.split_once(':').ok_or("invalid header")?;
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
        {
            return Err("invalid header".into());
        }
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "host" => {
                if req.host.replace(value.into()).is_some() {
                    return Err("duplicate Host".into());
                }
            }
            "origin" => {
                if req.origin.replace(value.into()).is_some() {
                    return Err("duplicate Origin".into());
                }
            }
            "content-length" => {
                if length.is_some()
                    || value.is_empty()
                    || !value.bytes().all(|b| b.is_ascii_digit())
                {
                    return Err("invalid Content-Length".into());
                }
                length = Some(
                    value
                        .parse::<usize>()
                        .map_err(|_| "invalid Content-Length")?,
                );
            }
            "transfer-encoding" => return Err("Transfer-Encoding unsupported".into()),
            _ => (),
        }
    }
    let length = length.unwrap_or(0);
    if length > MAX_HTTP.saturating_sub(used) {
        return Err("HTTP request exceeds 32 KiB".into());
    }
    req.body.resize(length, 0);
    reader
        .read_exact(&mut req.body)
        .map_err(|e| e.to_string())?;
    Ok(req)
}
fn respond(
    stream: &mut TcpStream,
    code: u16,
    content_type: &str,
    body: &str,
) -> std::io::Result<()> {
    let reason = match code {
        200 => "OK",
        202 => "Accepted",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        409 => "Conflict",
        503 => "Service Unavailable",
        _ => "Internal Server Error",
    };
    write!(stream,"HTTP/1.1 {code} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'\r\nConnection: close\r\n\r\n{body}",body.len())
}
fn handle_connection(
    mut stream: TcpStream,
    addr: SocketAddr,
    shared: Arc<Shared>,
    engine: Arc<Mutex<Engine>>,
) {
    let _ = stream.set_write_timeout(Some(HTTP_TIMEOUT));
    let req = match read_request(&stream) {
        Ok(r) => r,
        Err(e) => {
            let _ = respond(
                &mut stream,
                400,
                "application/json",
                &json!({"error":e}).to_string(),
            );
            return;
        }
    };
    let hosts = [
        format!("127.0.0.1:{}", addr.port()),
        format!("localhost:{}", addr.port()),
    ];
    let host_ok = req.host.as_ref().is_some_and(|h| hosts.contains(h));
    let origin_ok = req
        .origin
        .as_ref()
        .is_none_or(|o| hosts.iter().any(|h| o == &format!("http://{h}")));
    if !host_ok || (req.method == "POST" && !origin_ok) {
        let _ = respond(
            &mut stream,
            403,
            "application/json",
            &json!({"error":"localhost Host and same-origin Origin required"}).to_string(),
        );
        return;
    }
    if req.method == "GET" && req.path == "/" {
        let _ = respond(&mut stream, 200, "text/html; charset=utf-8", UI);
        return;
    }
    if req.method == "GET" && req.path == "/events" {
        let _ = events(&mut stream, &shared);
        return;
    }
    if req.method == "GET" && req.path == "/api/state" {
        let body = shared.state.lock().unwrap().snapshot().to_string();
        let _ = respond(&mut stream, 200, "application/json", &body);
        return;
    }
    if req.method == "GET" && req.path == "/api/sprites" {
        let _ = respond(
            &mut stream,
            200,
            "application/json",
            &bit_sprites().to_string(),
        );
        return;
    }
    if req.method == "GET" && req.path == "/api/connectors" {
        let state = shared.state.lock().unwrap();
        let body = json!({"connectors":state.connectors,"mcp_snippets":mcp_snippets(),
            "configuration_status":"No connectors loaded. Use a wrapper template above."});
        let _ = respond(&mut stream, 200, "application/json", &body.to_string());
        return;
    }
    let (code, mut body) = if req.method == "POST" {
        route_post(req, &shared, engine)
    } else {
        (404, json!({"error":"route not found"}))
    };
    body["server_id"] = json!(shared.state.lock().unwrap().server_id);
    let _ = respond(
        &mut stream,
        code,
        "application/json; charset=utf-8",
        &body.to_string(),
    );
}
fn events(stream: &mut TcpStream, shared: &Shared) -> std::io::Result<()> {
    let (tx, rx) = mpsc::sync_channel(32);
    let subscription = {
        let mut state = shared.state.lock().unwrap();
        if state.subscribers.len() >= 16 {
            None
        } else {
            let snapshot = state.snapshot().to_string();
            state.next_client += 1;
            let id = state.next_client;
            state.subscribers.push((id, tx));
            Some((id, snapshot))
        }
    };
    let Some((id, snapshot)) = subscription else {
        return respond(
            stream,
            503,
            "application/json",
            "{\"error\":\"too many event streams\"}",
        );
    };
    let result = (|| {
        // No socket write holds the prompt mutex, including the initial snapshot.
        write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nX-Content-Type-Options: nosniff\r\n\r\n")?;
        for event in ["state", "pipeline", "log", "tamper"] {
            write!(stream, "event: {event}\ndata: {snapshot}\n\n")?;
        }
        while !shared.stop.load(Ordering::SeqCst) {
            match rx.recv_timeout(HEARTBEAT) {
                Ok(frame) => stream.write_all(frame.as_bytes())?,
                Err(mpsc::RecvTimeoutError::Timeout) => stream.write_all(b": ping\n\n")?,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        Ok(())
    })();
    shared
        .state
        .lock()
        .unwrap()
        .subscribers
        .retain(|(client, _)| *client != id);
    result
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    input: String,
    delta: Option<i8>,
    armed: Option<bool>,
}
fn route_post(req: Request, shared: &Arc<Shared>, engine: Arc<Mutex<Engine>>) -> (u16, Value) {
    if req.path == "/api/mode" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Mode {
            policy_mode: String,
        }
        let mode = match serde_json::from_slice::<Mode>(&req.body) {
            Ok(mode) => match mode.policy_mode.as_str() {
                "strict" => "strict",
                "lease_kev" => "lease_kev",
                _ => {
                    return (
                        400,
                        json!({"error":"policy_mode must be strict or lease_kev"}),
                    )
                }
            },
            Err(_) => {
                return (
                    400,
                    json!({"error":"expected only policy_mode: strict or lease_kev"}),
                )
            }
        };
        let mut state = shared.state.lock().unwrap();
        if state.busy {
            return (
                409,
                json!({"error":"finish or deny the active action before changing mode"}),
            );
        }
        state.policy_mode = mode;
        state.kev = standby_kev();
        state.log(format!("Display mode: {mode}; all protected actions still require device policy and a verified receipt"));
        state.publish("state");
        return (200, state.snapshot());
    }
    if req.path == "/api/usb/reconnect" {
        // Never queue a serial exchange behind an approval or race a new action.
        let Ok(mut engine) = engine.try_lock() else {
            return (409, json!({"error":"device engine is busy"}));
        };
        {
            let state = shared.state.lock().unwrap();
            if state.busy {
                return (
                    409,
                    json!({"error":"finish or deny the active action before reconnecting"}),
                );
            }
        }
        let result = match &mut engine.backend {
            Backend::Sim(_) => {
                let mut state = shared.state.lock().unwrap();
                state.log("Simulator link active".into());
                state.publish("state");
                return (200, state.snapshot());
            }
            // ping opens/configures the tty and tcflush(TCIFLUSH) precedes Ping.
            Backend::Usb(usb) => usb.ping(),
        };
        let mut state = shared.state.lock().unwrap();
        let code = match result {
            Ok(pong) => {
                state.device_connected = true;
                state.armed = pong.armed;
                state.spent = pong.cumulative_spent_micro_usdc;
                state.error = None;
                state.log("Dabao USB reconnected: fresh Ping/Pong verified".into());
                200
            }
            Err(error) => {
                state.device_connected = false;
                state.armed = false;
                let error = state.redact(format!("USB reconnect failed: {error}"));
                state.error = Some(error.clone());
                state.log(error);
                503
            }
        };
        state.publish("state");
        return (code, state.snapshot());
    }
    if req.path == "/api/sim/input" {
        if shared.state.lock().unwrap().mode != "sim" {
            return (
                409,
                json!({"error":"Use physical OLED, ALPS encoder, OK/DENY and red PC8 toggle in USB mode"}),
            );
        }
        let input = match serde_json::from_slice::<Input>(&req.body) {
            Ok(v) => v,
            Err(e) => {
                return (
                    400,
                    json!({"error":format!("invalid simulator input: {e}")}),
                )
            }
        };
        let mut state = shared.state.lock().unwrap();
        let action = match input.input.as_str() {
            "RotaryDelta" => match input.delta {
                Some(-1) => FrictionInput::RotaryDelta(-1),
                Some(1) => FrictionInput::RotaryDelta(1),
                _ => return (400, json!({"error":"delta must be -1 or 1"})),
            },
            "PressOk" => FrictionInput::PressOk,
            "HoldOk" => FrictionInput::HoldOk,
            "PressDeny" => FrictionInput::PressDeny,
            "PressDenyVoiceSteer" => FrictionInput::PressDenyVoiceSteer,
            "SetArmed" => FrictionInput::SetArmed(input.armed.unwrap_or(!state.armed)),
            _ => return (400, json!({"error":"unknown physical input"})),
        };
        if let FrictionInput::SetArmed(a) = action {
            state.armed = a;
        }
        if let Some(p) = &mut state.prompt {
            p.handle_input(action);
        } else if !matches!(action, FrictionInput::SetArmed(_)) {
            return (409, json!({"error":"no pending physical review"}));
        }
        state.publish("state");
        shared.changed.notify_all();
        return (200, state.snapshot());
    }
    let known_trigger = req.path.strip_prefix("/api/trigger/").filter(|s| {
        matches!(
            *s,
            "x402-quote"
                | "hostile-lie"
                | "git-force-push"
                | "solana-transfer"
                | "direct-bypass"
                | "git-push"
                | "gh-issue-comment"
                | "webhook-send"
        )
    });
    if known_trigger.is_none()
        && !matches!(
            req.path.as_str(),
            "/api/reset" | "/api/tamper-check" | "/api/sandbox/exec"
        )
    {
        return (404, json!({"error":"route not found"}));
    }
    let command = if req.path == "/api/sandbox/exec" {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Exec {
            command: String,
        }
        match serde_json::from_slice::<Exec>(&req.body) {
            Ok(v) if !v.command.trim().is_empty() && v.command.len() <= 4096 => Some(v.command),
            _ => return (400, json!({"error":"command must contain 1..4096 bytes"})),
        }
    } else {
        None
    };
    {
        let mut state = shared.state.lock().unwrap();
        if state.busy {
            return (
                409,
                json!({"error":"an action is active; finish or deny its review before starting another or resetting"}),
            );
        }
        state.busy = true;
        state.kev = standby_kev();
        state.error = None;
        if matches!(
            known_trigger,
            Some(
                "x402-quote"
                    | "hostile-lie"
                    | "git-force-push"
                    | "solana-transfer"
                    | "git-push"
                    | "gh-issue-comment"
                    | "webhook-send"
            )
        ) {
            state.last_prompt = Value::Null;
            state.receipt = Value::Null;
        }
        if matches!(known_trigger, Some("x402-quote" | "hostile-lie")) {
            state.x402 = Value::Null;
        }
        match known_trigger {
            Some("git-push") => state.github = Value::Null,
            Some("gh-issue-comment") => state.issue = Value::Null,
            Some("webhook-send") => state.webhook = Value::Null,
            Some("solana-transfer") => state.solana = Value::Null,
            _ => (),
        }
        state.pipeline = ["active", "idle", "idle", "idle", "idle"];
        state.log(format!("Started {}", req.path));
        state.publish("pipeline");
    }
    let path = req.path.clone();
    let s = shared.clone();
    let worker = thread::spawn(move || {
        let mut engine = engine.lock().unwrap();
        let result = (|| {
            if let Some(name) = path.strip_prefix("/api/trigger/") {
                return trigger(name, &req.body, &mut engine, &s);
            } else if path == "/api/reset" {
                let summary = engine.ownership.reset()?;
                let (github_synced, warning) =
                    sync_github(&engine.ownership, engine.live.as_deref());
                engine.github_synced = github_synced;
                engine.github_commit = None;
                let sim = matches!(engine.backend, Backend::Sim(_));
                if sim {
                    engine.backend = simulator(&engine.dir)?;
                }
                let mut state = s.state.lock().unwrap();
                if sim {
                    state.armed = true;
                    state.spent = 0;
                }
                state.ui_tick = Value::Null;
                state.kev = standby_kev();
                state.prompt = None;
                state.last_prompt = Value::Null;
                state.receipt = Value::Null;
                state.baseline = summary.remote_head.clone();
                state.head.clone_from(&summary.remote_head);
                state.scratch_head = summary.remote_head;
                state.x402 = Value::Null;
                state.solana = Value::Null;
                state.github_synced = github_synced;
                state.github = Value::Null;
                state.issue = Value::Null;
                state.webhook = Value::Null;
                state.sandbox = Value::Null;
                state.tamper = Value::Null;
                state.logs.clear();
                if let Some(warning) = warning {
                    state.log(warning);
                }
            } else if path == "/api/tamper-check" {
                let value = tamper(&engine)?;
                let mut state = s.state.lock().unwrap();
                state.tamper = value;
                state.publish("tamper");
            } else if let Some(command) = command {
                let output = run_command(
                    &engine.dir,
                    vec!["/bin/bash".into(), "-c".into(), command.into()],
                    s.clone(),
                    true,
                )?;
                let outcome = if output["timed_out"] == true {
                    ActionOutcome::Blocked("sandbox command timed out".into())
                } else if output["exit_code"] == 0 {
                    ActionOutcome::Completed
                } else {
                    ActionOutcome::Blocked(format!("sandbox command exit {}", output["exit_code"]))
                };
                s.state.lock().unwrap().sandbox = output;
                return Ok(outcome);
            }
            Ok::<ActionOutcome, String>(ActionOutcome::Completed)
        })();
        // USB ping is serialized with review; never interleave NDJSON exchanges.
        if let Backend::Usb(usb) = &mut engine.backend {
            match usb.ping() {
                Ok(pong) => {
                    let mut state = s.state.lock().unwrap();
                    state.device_connected = true;
                    state.armed = pong.armed;
                    state.spent = pong.cumulative_spent_micro_usdc;
                }
                Err(e) => {
                    let mut state = s.state.lock().unwrap();
                    state.device_connected = false;
                    state.armed = false;
                    state.log(format!("Heartbeat failed: {e}"));
                }
            }
        }
        let audit = read_audit(&engine.dir, engine.backend.pin());
        let head = playground::git(
            &engine.dir.join("remote.git"),
            &["rev-parse", "refs/heads/main"],
        );
        let mut state = s.state.lock().unwrap();
        // Refresh even after a blocked gateway, which still appends signed evidence.
        let refresh = (|| {
            state.audit = audit?;
            let head = head?;
            if head != state.scratch_head {
                state.head.clone_from(&head);
                state.scratch_head = head;
            }
            Ok::<(), String>(())
        })();
        let result = match (result, refresh) {
            (Err(action), Err(refresh)) => {
                Err(format!("{action}; evidence refresh failed: {refresh}"))
            }
            (Err(e), _) | (_, Err(e)) => Err(e),
            (Ok(outcome), Ok(())) => Ok(outcome),
        };
        state.busy = false;
        state.prompt = None;
        let blocked = !matches!(result, Ok(ActionOutcome::Completed));
        state.pipeline = if blocked {
            ["pass", "pass", "pass", "pass", "blocked"]
        } else {
            ["pass"; 5]
        };
        match result {
            Err(e) | Ok(ActionOutcome::Blocked(e)) => {
                let e = state.redact(e);
                state.error = Some(e.clone());
                state.log(format!("Blocked {path}: {e}"));
            }
            Ok(ActionOutcome::Completed) => state.log(format!("Completed {path}")),
        }
        state.publish("pipeline");
        state.publish("state");
        s.changed.notify_all();
    });
    let mut workers = shared.workers.lock().unwrap();
    let mut i = 0;
    while i < workers.len() {
        if workers[i].is_finished() {
            let _ = workers.swap_remove(i).join();
        } else {
            i += 1;
        }
    }
    workers.push(worker);
    drop(workers);
    // Return a concrete prompt when ready, or a completed result for fast paths.
    // This wait releases the input mutex and has an absolute upper bound.
    let deadline = Instant::now() + Duration::from_millis(300);
    let mut state = shared.state.lock().unwrap();
    while state.busy && state.prompt.is_none() && Instant::now() < deadline {
        state = shared
            .changed
            .wait_timeout(state, deadline.saturating_duration_since(Instant::now()))
            .unwrap()
            .0;
    }
    let mut body = state.snapshot();
    body["accepted"] = json!(true);
    if let Some(p) = &state.prompt {
        let view = p.view();
        body["challenge_id"] = view["challenge_id"].clone();
        body["confirm_code"] = view["confirm_code"].clone();
    }
    if req.path == "/api/tamper-check" && !state.busy {
        if let Some(t) = state.tamper.as_object() {
            for (key, value) in t {
                body[key] = value.clone();
            }
        }
    }
    (if state.busy { 202 } else { 200 }, body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use signet_proto::{Decision, FrictionStatus, RiskTier};

    fn review() -> Prompt {
        let request = crate::gateway::challenge(
            "stop-latch",
            b"reviewed-action",
            RiskTier::T1,
            vec!["Review action".into()],
        );
        let session = FrictionSession::new(RiskTier::T1, true, 1, None, &request.nonce);
        Prompt {
            request,
            lines: vec!["Review action".into()],
            escalation_reason: Some(EscalationReason::None),
            session: Some(session),
            cancelled_by_stop: false,
        }
    }

    #[test]
    fn usb_review_keeps_the_device_tier_unknown_until_a_receipt() {
        let mut prompt = review();
        prompt.session = None;
        prompt.escalation_reason = None;
        let view = prompt.view();
        assert_eq!(view["host_claimed_tier"], "T1");
        assert_eq!(view["effective_tier"], Value::Null);
        assert_eq!(view["escalation_reason"], Value::Null);
    }

    #[test]
    fn approved_prompt_keeps_stop_latched_after_rearming_before_commit() {
        let mut sim =
            MockTuiTransport::new(PolicyConfig::default(), TuiDriver::scripted(vec![], None));
        let mut prompt = review();
        prompt.handle_input(FrictionInput::PressOk);
        assert_eq!(
            prompt.session.as_ref().unwrap().status(),
            FrictionStatus::Approved
        );
        prompt.handle_input(FrictionInput::SetArmed(false));
        prompt.handle_input(FrictionInput::SetArmed(true));
        assert!(prompt.session.as_ref().unwrap().is_armed());
        let receipt = prompt.finish_simulator(&mut sim, true).unwrap();
        assert_eq!(receipt.decision, Decision::KillSwitch);
        verify_receipt(&receipt, sim.expected_pubkey()).unwrap();
        assert!(sim.policy().is_armed());
        let mut next = review();
        next.handle_input(FrictionInput::PressOk);
        assert_eq!(
            next.finish_simulator(&mut sim, true).unwrap().decision,
            Decision::Allow
        );
    }
}
