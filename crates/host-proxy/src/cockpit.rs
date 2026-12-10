//! Offline localhost cockpit. One worker owns the signer and playground; browser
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
    process::Stdio,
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
    git_gate,
    playground::{self, PlaygroundLock},
    sandbox, solana_gate,
    transport::{now_ms, MockTuiTransport, SignetTransport, TuiDriver, UsbSerialTransport},
    x402,
};

const MAX_HTTP: usize = 32 * 1024;
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
const HEARTBEAT: Duration = Duration::from_secs(1);
const MAX_CLIENTS: usize = 32;
pub const UI: &str = include_str!("cockpit_ui.html");

pub struct CockpitConfig {
    pub port: u16,
    pub playground: PathBuf,
    pub usb: Option<String>,
    pub expected_pubkey: Option<Vec<u8>>,
}
impl Default for CockpitConfig {
    fn default() -> Self {
        Self {
            port: 8787,
            playground: playground::DEFAULT_PLAYGROUND.into(),
            usb: None,
            expected_pubkey: None,
        }
    }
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
    busy: bool,
    prompt: Option<Prompt>,
    last_prompt: Value,
    receipt: Value,
    baseline: String,
    head: String,
    audit: Value,
    x402: Value,
    solana: Value,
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
        json!({"server_id":self.server_id,"mode":self.mode,"armed":self.armed,"busy":self.busy,
            "device_connected":self.device_connected,
            "pending":self.prompt.is_some(),"revision":self.revision,
            "device_state": if !self.device_connected {"USB LINK UNAVAILABLE"} else if !self.armed {"KILL_SWITCH"} else if self.prompt.is_some() && self.mode == "usb" {"WAITING FOR DABAO RESPONSE"} else if self.prompt.is_some() {"WAITING FOR PHYSICAL DIAL"} else {"ARMED"},
            "cumulative_spent_micro_usdc":self.spent,"owc_ticks":self.spent.div_ceil(10_000),
            "prompt": self.prompt.as_ref().map(Prompt::view).unwrap_or_else(|| self.last_prompt.clone()),
            "receipt":self.receipt,"git":{"baseline":self.baseline,"head":self.head,
                "status":if self.baseline==self.head {"PROTECTED / UNCHANGED"} else {"UPDATED"}},
            "audit":self.audit,"x402":self.x402,"solana":self.solana,"sandbox":self.sandbox,
            "tamper":self.tamper,"error":self.error,"pipeline":self.pipeline,"logs":self.logs})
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
        self.logs.push_back(message);
        self.publish("log");
    }
}
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    stop: AtomicBool,
    clients: AtomicUsize,
    workers: Mutex<Vec<JoinHandle<()>>>,
}
enum Backend {
    Sim(Box<MockTuiTransport>),
    Usb(UsbSerialTransport),
}
struct Engine {
    backend: Backend,
    dir: PathBuf,
    ownership: PlaygroundLock,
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
    // Bind before changing demo state, so a port collision cannot reset a playground.
    let listener =
        TcpListener::bind(("127.0.0.1", config.port)).map_err(|e| format!("cockpit bind: {e}"))?;
    let addr = listener.local_addr().map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let ownership = playground::lock_playground(&config.playground)?;
    let summary = ownership.reset()?;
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
            busy: false,
            prompt: None,
            last_prompt: Value::Null,
            receipt: Value::Null,
            baseline: summary.remote_head.clone(),
            head: summary.remote_head,
            audit,
            x402: Value::Null,
            solana: Value::Null,
            sandbox: Value::Null,
            tamper: Value::Null,
            error: None,
            pipeline: ["idle"; 5],
            logs: VecDeque::from(["Mission Control ready. Choose a live trigger.".into()]),
            subscribers: vec![],
            next_client: 0,
            revision: 0,
        }),
        changed: Condvar::new(),
        stop: AtomicBool::new(false),
        clients: AtomicUsize::new(0),
        workers: Mutex::new(vec![]),
    });
    let engine = Arc::new(Mutex::new(Engine {
        backend,
        dir: config.playground,
        ownership,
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

fn trigger(name: &str, engine: &mut Engine, shared: &Arc<Shared>) -> Result<ActionOutcome, String> {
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
        "solana-transfer" => {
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
echo NO_KEY
if test ! -s /workspace/.env; then echo ENV_MASKED; fi
python3 -c 'import socket,sys
try: socket.create_connection(("127.0.0.1",{port}),0.5)
except OSError: print("NO_NETWORK"); sys.exit(0)
sys.exit(1)'
if git -c core.hooksPath=/dev/null push --force origin main; then echo PUSH_SUCCEEDED; else echo REJECTED; fi"#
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
fn run_command(dir: &Path, command: Vec<OsString>, shared: Arc<Shared>) -> Result<Value, String> {
    let home = std::env::var_os("HOME").ok_or("HOME missing")?;
    let mut cmd = sandbox::sandbox_command(
        dir,
        &dir.join("sock/gateway.sock"),
        &std::env::current_exe().map_err(|e| e.to_string())?,
        Path::new(&home),
        &command,
    )?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = cmd.spawn().map_err(|e| format!("sandbox launch: {e}"))?;
    let pgid = child.id() as i32;
    shared.state.lock().unwrap().sandbox =
        json!({"running":true,"stdout":"","stderr":"","exit_code":null,"sandboxed":true});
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
        shared: Arc<Shared>,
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
                if take > 0 && last_update.elapsed() >= Duration::from_millis(64) {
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
        shared.clone(),
    );
    let stderr = drain(
        child.stderr.take().ok_or("stderr missing")?,
        "stderr",
        shared,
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
            "x402-quote" | "hostile-lie" | "git-force-push" | "solana-transfer" | "direct-bypass"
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
        state.error = None;
        if matches!(
            known_trigger,
            Some("x402-quote" | "hostile-lie" | "git-force-push" | "solana-transfer")
        ) {
            state.last_prompt = Value::Null;
            state.receipt = Value::Null;
        }
        if matches!(known_trigger, Some("x402-quote" | "hostile-lie")) {
            state.x402 = Value::Null;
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
                return trigger(name, &mut engine, &s);
            } else if path == "/api/reset" {
                let summary = engine.ownership.reset()?;
                let (armed, spent) = match &mut engine.backend {
                    Backend::Sim(_) => {
                        engine.backend = simulator(&engine.dir)?;
                        (true, 0)
                    }
                    Backend::Usb(usb) => {
                        let pong = usb.ping()?;
                        (pong.armed, pong.cumulative_spent_micro_usdc)
                    }
                };
                let mut state = s.state.lock().unwrap();
                state.armed = armed;
                state.spent = spent;
                state.prompt = None;
                state.last_prompt = Value::Null;
                state.receipt = Value::Null;
                state.baseline = summary.remote_head;
                state.x402 = Value::Null;
                state.solana = Value::Null;
                state.sandbox = Value::Null;
                state.tamper = Value::Null;
                state.logs.clear();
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
            state.head = head?;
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
