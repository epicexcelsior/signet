use std::collections::VecDeque;
use std::fmt;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
#[cfg(target_os = "linux")]
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
use std::{
    fs::OpenOptions,
    io::Read,
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    sync::Mutex,
    time::Instant,
};

use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
#[cfg(unix)]
use signet_proto::HeartbeatPing;
use signet_proto::{
    canonical_receipt_digest, signing_digest, ActionKind, ChallengeRequest, Decision,
    EscalationReason, FrictionInput, FrictionSession, FrictionStatus, HeartbeatPong, PolicyConfig,
    PolicyRejection, PolicyState, RiskTier, SignedReceipt, UiTick, WireFrame, HEARTBEAT_TIMEOUT_MS,
    MAX_CHALLENGE_TTL_MS, MAX_FRAME_BYTES, PROTOCOL_VERSION,
};

use crate::crypto::LocalSigner;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as u64
}

pub trait SignetTransport {
    fn expected_pubkey(&self) -> Option<&[u8]>;
    fn ping(&mut self) -> Result<HeartbeatPong, String>;
    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String>;
}

#[derive(Debug, Clone)]
pub enum TuiDriver {
    /// Interactive terminal simulator using `crossterm` raw key events.
    Interactive,
    /// Deterministic scripted inputs for automated tests and non-TTY demos.
    Scripted {
        inputs: VecDeque<FrictionInput>,
        voice_steer_note: Option<String>,
    },
}

impl TuiDriver {
    pub fn scripted(inputs: Vec<FrictionInput>, voice_steer_note: Option<String>) -> Self {
        Self::Scripted {
            inputs: inputs.into(),
            voice_steer_note,
        }
    }
}

/// Interactive terminal hardware simulator mirroring Dabao's OLED/TFT + ALPS encoder + buttons + stop switch.
pub struct MockTuiTransport {
    policy: PolicyState,
    signer: LocalSigner,
    signer_pubkey: Vec<u8>,
    driver: TuiDriver,
}

impl MockTuiTransport {
    pub fn new(config: PolicyConfig, driver: TuiDriver) -> Self {
        Self::with_signer(config, LocalSigner::generate(), driver)
    }

    pub fn with_signer(config: PolicyConfig, signer: LocalSigner, driver: TuiDriver) -> Self {
        Self {
            policy: PolicyState::new(config, 0),
            signer_pubkey: signer.pubkey_compressed(),
            signer,
            driver,
        }
    }

    pub fn policy(&self) -> &PolicyState {
        &self.policy
    }

    pub fn policy_mut(&mut self) -> &mut PolicyState {
        &mut self.policy
    }

    pub fn set_driver(&mut self, driver: TuiDriver) {
        self.driver = driver;
    }

    fn sign_receipt(
        &self,
        req: &ChallengeRequest,
        effective_tier: RiskTier,
        decision: Decision,
        request_voice_steer: bool,
        voice_steer_note: Option<String>,
        signed_digest: [u8; 32],
    ) -> Result<SignedReceipt, String> {
        let device_ts_ms = now_ms();
        let policy_epoch = self.policy.policy_epoch();
        let cumulative_spent = self.policy.cumulative_spent_micro_usdc();
        let eip3009_signature =
            if req.kind == ActionKind::X402Payment && decision == Decision::Allow {
                Some(self.signer.sign_eip3009_recoverable(&signed_digest)?)
            } else {
                None
            };
        let receipt_digest = canonical_receipt_digest(
            PROTOCOL_VERSION,
            &req.challenge_id,
            effective_tier,
            decision,
            request_voice_steer,
            voice_steer_note.as_deref(),
            &signed_digest,
            eip3009_signature.as_deref(),
            policy_epoch,
            cumulative_spent,
            device_ts_ms,
        );
        let signature = self.signer.sign_prehash(&receipt_digest)?;
        Ok(SignedReceipt {
            v: PROTOCOL_VERSION,
            challenge_id: req.challenge_id.clone(),
            effective_tier,
            decision,
            request_voice_steer,
            voice_steer_note,
            signed_digest,
            signature,
            eip3009_signature,
            signer_pubkey: self.signer_pubkey.clone(),
            policy_epoch,
            cumulative_spent_micro_usdc: cumulative_spent,
            device_ts_ms,
        })
    }

    fn compute_on_device_digest(req: &ChallengeRequest) -> [u8; 32] {
        match (&req.kind, &req.eip3009) {
            (ActionKind::X402Payment, Some(intent)) => signing_digest(intent),
            _ => req.action_hash,
        }
    }

    pub(crate) fn build_display_lines(
        req: &ChallengeRequest,
        reason: EscalationReason,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        if reason != EscalationReason::None {
            lines.push(format!("!! ESCALATED: {:?} !!", reason));
        }
        if let Some(intent) = &req.eip3009 {
            lines.push(format!(
                "USDC ${}.{:06} (chain {})",
                intent.value_micro_usdc / 1_000_000,
                intent.value_micro_usdc % 1_000_000,
                intent.chain_id
            ));
            for (label, address) in [
                ("TO", intent.to),
                ("CONTRACT", intent.verifying_contract),
                ("FROM", intent.from),
            ] {
                let address = hex::encode(address);
                let (first, rest) = address.split_at(20);
                lines.push(format!("{label} 0x{first}"));
                lines.push(format!("{label}    {rest}"));
            }
        }
        lines.extend(req.summary_lines.iter().cloned());
        if lines.is_empty() {
            lines.push("(empty summary)".into());
        }
        lines
    }

    fn run_interactive_session(
        &mut self,
        session: &mut FrictionSession,
        lines: &[String],
        expires_ms: u64,
    ) -> Result<Option<String>, String> {
        let mut stderr = io::stderr();
        enable_raw_mode().map_err(|e| format!("failed to enable raw terminal: {e}"))?;
        let mut voice_note = None;

        let loop_res: Result<(), String> = (|| {
            while !session.is_terminal() {
                if now_ms() > expires_ms {
                    session.handle_input(FrictionInput::TickTimeout);
                    break;
                }
                render_oled_frame(
                    &mut stderr,
                    session,
                    lines,
                    self.policy.cumulative_spent_micro_usdc(),
                )
                .map_err(|e| format!("render error: {e}"))?;
                if event::poll(Duration::from_millis(250)).map_err(|e| e.to_string())? {
                    if now_ms() > expires_ms {
                        session.handle_input(FrictionInput::TickTimeout);
                    } else if let Event::Key(key) = event::read().map_err(|e| e.to_string())? {
                        match key.code {
                            KeyCode::Char('j') | KeyCode::Down => {
                                session.handle_input(FrictionInput::RotaryDelta(1));
                            }
                            KeyCode::Char('k') | KeyCode::Up => {
                                session.handle_input(FrictionInput::RotaryDelta(-1));
                            }
                            KeyCode::Enter => {
                                session.handle_input(FrictionInput::PressOk);
                            }
                            KeyCode::Char('h') | KeyCode::Char('H') => {
                                session.handle_input(FrictionInput::HoldOk);
                            }
                            KeyCode::Char('d') | KeyCode::Char('D') | KeyCode::Esc => {
                                session.handle_input(FrictionInput::PressDeny);
                            }
                            KeyCode::Char('v') | KeyCode::Char('V') => {
                                session.handle_input(FrictionInput::PressDenyVoiceSteer);
                            }
                            KeyCode::Char('s') | KeyCode::Char('S') => {
                                let new_armed = !session.is_armed();
                                self.policy.set_armed(new_armed);
                                session.handle_input(FrictionInput::SetArmed(new_armed));
                            }
                            _ => {}
                        }
                    }
                }
            }
            render_oled_frame(
                &mut stderr,
                session,
                lines,
                self.policy.cumulative_spent_micro_usdc(),
            )
            .map_err(|e| format!("render error: {e}"))?;
            Ok(())
        })();

        let _ = disable_raw_mode();
        let _ = writeln!(stderr);
        loop_res?;

        if matches!(
            session.status(),
            FrictionStatus::Denied {
                request_voice_steer: true
            }
        ) {
            let _ = write!(
                stderr,
                "[SIGNET SPEAK-TO-STEER] Type redirect instruction for agent: "
            );
            let _ = stderr.flush();
            let mut note = String::new();
            match File::open("/dev/tty") {
                Ok(tty) => BufReader::new(tty).read_line(&mut note),
                Err(_) => io::stdin().read_line(&mut note),
            }
            .map_err(|e| format!("failed to read Speak-to-Steer note: {e}"))?;
            let trimmed = note.trim();
            if !trimmed.is_empty() {
                voice_note = Some(trimmed.to_string());
            }
        }
        Ok(voice_note)
    }
}

impl SignetTransport for MockTuiTransport {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        Some(&self.signer_pubkey)
    }

    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        Ok(HeartbeatPong {
            v: PROTOCOL_VERSION,
            armed: self.policy.is_armed(),
            cumulative_spent_micro_usdc: self.policy.cumulative_spent_micro_usdc(),
            device_ts_ms: now_ms(),
        })
    }

    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let now = now_ms();
        let on_device_digest = Self::compute_on_device_digest(req);

        let verdict = match self.policy.evaluate(req, now) {
            Ok(v) => v,
            Err(PolicyRejection::KillSwitchDisarmed) => {
                return self.sign_receipt(
                    req,
                    req.host_claimed_tier,
                    Decision::KillSwitch,
                    false,
                    None,
                    on_device_digest,
                );
            }
            Err(PolicyRejection::ExpiredChallenge) => {
                return self.sign_receipt(
                    req,
                    req.host_claimed_tier,
                    Decision::Timeout,
                    false,
                    None,
                    on_device_digest,
                );
            }
            Err(other) => {
                return self.sign_receipt(
                    req,
                    RiskTier::T3,
                    Decision::Deny,
                    false,
                    Some(format!("policy rejection: {other:?}")),
                    on_device_digest,
                );
            }
        };

        let display_lines = Self::build_display_lines(req, verdict.reason);
        let mut session = FrictionSession::new(
            verdict.effective_tier,
            self.policy.is_armed(),
            display_lines.len(),
            req.confirm_code.as_deref(),
            &req.nonce,
        );

        let voice_note = if session.is_terminal() {
            None
        } else {
            match &mut self.driver {
                TuiDriver::Interactive => {
                    self.run_interactive_session(&mut session, &display_lines, req.expires_ms)?
                }
                TuiDriver::Scripted {
                    inputs,
                    voice_steer_note,
                } => {
                    let note_clone = voice_steer_note.clone();
                    while !session.is_terminal() {
                        match inputs.pop_front() {
                            Some(inp) => {
                                if let FrictionInput::SetArmed(a) = inp {
                                    self.policy.set_armed(a);
                                }
                                session.handle_input(inp);
                            }
                            None => {
                                // Fail closed if scripted inputs run out before approval.
                                session.handle_input(FrictionInput::PressDeny);
                                break;
                            }
                        }
                    }
                    if matches!(
                        session.status(),
                        FrictionStatus::Denied {
                            request_voice_steer: true
                        }
                    ) {
                        note_clone
                    } else {
                        None
                    }
                }
            }
        };

        self.finish_session(req, &session, verdict.effective_tier, voice_note)
    }
}

impl MockTuiTransport {
    /// Complete the shared friction FSM identically for terminal and browser input.
    pub(crate) fn finish_session(
        &mut self,
        req: &ChallengeRequest,
        session: &FrictionSession,
        effective_tier: RiskTier,
        voice_note: Option<String>,
    ) -> Result<SignedReceipt, String> {
        let (decision, request_voice_steer) = match session.status() {
            FrictionStatus::AutoApproved | FrictionStatus::Approved => {
                match self.policy.commit_approval(req, now_ms()) {
                    Ok(_) => (Decision::Allow, false),
                    Err(PolicyRejection::ExpiredChallenge) => (Decision::Timeout, false),
                    Err(e) => return Err(format!("policy commit failed: {e:?}")),
                }
            }
            FrictionStatus::Denied {
                request_voice_steer,
            } => (Decision::Deny, request_voice_steer),
            FrictionStatus::KillSwitch => (Decision::KillSwitch, false),
            FrictionStatus::TimedOut => (Decision::Timeout, false),
            FrictionStatus::AwaitingInput => (Decision::Deny, false),
        };

        self.sign_receipt(
            req,
            effective_tier,
            decision,
            request_voice_steer,
            voice_note,
            Self::compute_on_device_digest(req),
        )
    }
}

fn render_oled_frame(
    out: &mut impl Write,
    session: &FrictionSession,
    lines: &[String],
    spent_micro_usdc: u64,
) -> io::Result<()> {
    let armed_str = if session.is_armed() { "ARMED" } else { "KILL!" };
    let line_text = lines
        .get(session.scroll_pos())
        .map(String::as_str)
        .unwrap_or("");
    let scroll_str = format!("{}/{}", session.scroll_pos() + 1, lines.len().max(1));
    let code_bytes = session.confirm_code();
    let code_str = format!("{}{}", code_bytes[0] as char, code_bytes[1] as char);
    let dialed = session.dialed_code();
    let d0 = dialed[0].unwrap_or('_');
    let d1 = dialed[1].unwrap_or('_');

    write!(out, "\r\x1b[2J\x1b[H")?;
    writeln!(
        out,
        "+--------------------------------------------------+\r"
    )?;
    writeln!(
        out,
        "| SIGNET DABAO SIM | {:<5} | {} | ${:.2}/$1.00       |\r",
        armed_str,
        session.tier().as_str(),
        spent_micro_usdc as f64 / 1_000_000.0
    )?;
    writeln!(
        out,
        "+--------------------------------------------------+\r"
    )?;
    let safe_text: String = line_text
        .chars()
        .map(|ch| if ch.is_control() { '�' } else { ch })
        .collect();
    writeln!(
        out,
        "| Line {:<5} {:<37} |\r",
        scroll_str,
        truncate(&safe_text, 37)
    )?;
    match session.tier() {
        RiskTier::T0 => writeln!(
            out,
            "| T0: Autonomous micro-action (auto-sign)          |\r"
        )?,
        RiskTier::T1 => writeln!(
            out,
            "| T1: [Enter]=OK  [d]=DENY  [v]=STEER  [s]=KILL    |\r"
        )?,
        RiskTier::T2 => {
            let lock = if session.scrolled_to_end() {
                "UNLOCKED -> Press [h] HOLD OK"
            } else {
                "LOCKED -> Scroll [j/k] to end"
            };
            writeln!(out, "| T2: {:<44} |\r", lock)?;
        }
        RiskTier::T3 => {
            if !session.scrolled_to_end() {
                writeln!(
                    out,
                    "| T3 NUCLEAR: Scroll [j/k] ALL lines first!        |\r"
                )?;
            } else {
                writeln!(
                    out,
                    "| T3 CODE [{}] Dial:[{}{}] Wheel:[{}] [Enter]Lock    |\r",
                    code_str,
                    d0,
                    d1,
                    session.current_dial_char()
                )?;
            }
        }
    }
    writeln!(
        out,
        "| Keys: [j/k]Rotary [Enter]OK [h]Hold [d]Deny      |\r"
    )?;
    writeln!(
        out,
        "|       [v]Deny+VoiceSteer [s]RedStopSwitch        |\r"
    )?;
    writeln!(
        out,
        "+--------------------------------------------------+\r"
    )?;
    out.flush()
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().nth(max_chars).is_some() && max_chars >= 3 {
        let mut out: String = s.chars().take(max_chars - 3).collect();
        out.push_str("...");
        out
    } else {
        s.chars().take(max_chars).collect()
    }
}

/// Callback invoked whenever an additive `ui_tick` telemetry frame arrives over USB-CDC.
pub type UiTickSink = Arc<dyn Fn(UiTick) + Send + Sync>;

#[cfg(unix)]
struct SerialLink {
    file: File,
    pending: Vec<u8>,
    startup_pending: bool,
}

/// NDJSON over a Unix USB-CDC device such as `/dev/ttyACM0`.
#[derive(Clone)]
pub struct UsbSerialTransport {
    pub device_path: String,
    pub timeout_ms: u64,
    pub approval_timeout_ms: u64,
    pub expected_pubkey: Option<Vec<u8>>,
    pub ui_tick_sink: Option<UiTickSink>,
    #[cfg(unix)]
    ui_link: Arc<Mutex<Option<SerialLink>>>,
}

impl fmt::Debug for UsbSerialTransport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UsbSerialTransport")
            .field("device_path", &self.device_path)
            .field("timeout_ms", &self.timeout_ms)
            .field("approval_timeout_ms", &self.approval_timeout_ms)
            .field("expected_pubkey", &self.expected_pubkey)
            .field("has_ui_tick_sink", &self.ui_tick_sink.is_some())
            .finish()
    }
}

/// Read the USB parent identity through Linux's tty device symlink.
#[cfg(target_os = "linux")]
pub fn usb_identity_from_sysfs(
    sysfs_class_tty: &Path,
    dev_path: &Path,
) -> Option<(String, String)> {
    // Resolve symlinks (e.g. /dev/signet-dabao -> /dev/ttyACM0) and reject nonexistent paths.
    let resolved = std::fs::canonicalize(dev_path).ok()?;
    let parent = sysfs_class_tty
        .join(resolved.file_name()?)
        .join("device/..");
    let vendor = std::fs::read_to_string(parent.join("idVendor")).ok()?;
    let product = std::fs::read_to_string(parent.join("idProduct")).ok()?;
    Some((
        vendor.trim().to_ascii_lowercase(),
        product.trim().to_ascii_lowercase(),
    ))
}

#[cfg(target_os = "linux")]
pub fn detect_boot1_hint_from_sysfs(
    sysfs_class_tty: &Path,
    dev_path: &Path,
) -> Option<&'static str> {
    let (vendor, product) = usb_identity_from_sysfs(sysfs_class_tty, dev_path)?;
    if vendor == "1d50" && product == "6196" {
        Some("Dabao is enumerated as 1d50:6196 (boot1 bootloader) instead of 1d50:6197 (Xous); first sync and cleanly unmount BAOCHIP, then press PROG to boot Xous (or run 'sudo usbreset 1d50:6196' if the OLED already shows ARMED).")
    } else {
        None
    }
}

impl UsbSerialTransport {
    pub fn new(device_path: impl Into<String>) -> Self {
        Self {
            device_path: device_path.into(),
            timeout_ms: HEARTBEAT_TIMEOUT_MS,
            approval_timeout_ms: MAX_CHALLENGE_TTL_MS,
            expected_pubkey: None,
            ui_tick_sink: None,
            #[cfg(unix)]
            ui_link: Arc::default(),
        }
    }

    pub fn with_expected_pubkey(mut self, expected_pubkey: Vec<u8>) -> Self {
        self.expected_pubkey = Some(expected_pubkey);
        self
    }

    pub fn with_timeout_ms(mut self, timeout_ms: u64) -> Self {
        self.timeout_ms = timeout_ms;
        self
    }

    pub fn with_ui_tick_sink(mut self, sink: UiTickSink) -> Self {
        self.ui_tick_sink = Some(sink);
        self
    }

    /// Observe any idle `ui_tick` frames arriving within `wait_ms` without flushing or transmitting.
    #[cfg(unix)]
    pub fn drain_ui_ticks(&self, wait_ms: u64) -> Result<usize, String> {
        self.with_serial(|serial, pending, _startup| {
            let deadline = Instant::now()
                .checked_add(Duration::from_millis(wait_ms))
                .ok_or("serial timeout is too large")?;
            let mut seen = 0usize;
            loop {
                let line = match read_line_deadline(serial, pending, deadline) {
                    Ok(line) => line,
                    Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                    Err(e) => return Err(format!("read failed: {e}")),
                };
                if let Ok(text) = std::str::from_utf8(&line) {
                    if let Ok(WireFrame::UiTick(tick)) = Self::decode_ndjson_frame(text) {
                        if let Some(sink) = &self.ui_tick_sink {
                            sink(tick);
                        }
                        seen += 1;
                    }
                }
            }
            Ok(seen)
        })
    }

    #[cfg(not(unix))]
    pub fn drain_ui_ticks(&self, _wait_ms: u64) -> Result<usize, String> {
        Ok(0)
    }

    pub(crate) fn reopen_ui_link(&self) {
        #[cfg(unix)]
        if let Ok(mut link) = self.ui_link.lock() {
            *link = None;
        }
    }

    pub fn encode_ndjson_frame(frame: &WireFrame) -> Result<Vec<u8>, String> {
        Self::check_version(frame)?;
        let mut line = serde_json::to_string(frame).map_err(|e| format!("encode error: {e}"))?;
        line.push('\n');
        if line.len() > MAX_FRAME_BYTES {
            return Err(format!(
                "frame exceeds MAX_FRAME_BYTES ({} > {})",
                line.len(),
                MAX_FRAME_BYTES
            ));
        }
        Ok(line.into_bytes())
    }

    pub fn decode_ndjson_frame(line: &str) -> Result<WireFrame, String> {
        if line.len() + usize::from(!line.ends_with('\n')) > MAX_FRAME_BYTES {
            return Err("incoming frame exceeds MAX_FRAME_BYTES".into());
        }
        let line = line
            .strip_suffix("\r\n")
            .or_else(|| line.strip_suffix('\n'))
            .unwrap_or(line);
        if line.contains(['\n', '\r']) {
            return Err("incoming frame contains an embedded newline".into());
        }
        let frame = serde_json::from_str(line).map_err(|e| format!("decode error: {e}"))?;
        Self::check_version(&frame)?;
        Ok(frame)
    }

    fn check_version(frame: &WireFrame) -> Result<(), String> {
        let version = match frame {
            WireFrame::Ping(ping) => ping.v,
            WireFrame::Pong(pong) => pong.v,
            WireFrame::Challenge(challenge) => challenge.v,
            WireFrame::Receipt(receipt) => receipt.v,
            WireFrame::UiTick(tick) => tick.v,
        };
        if version != PROTOCOL_VERSION {
            return Err(format!("unsupported frame protocol version {version}"));
        }
        Ok(())
    }

    #[cfg(unix)]
    fn with_serial<T>(
        &self,
        exchange: impl FnOnce(&mut File, &mut Vec<u8>, &mut bool) -> Result<T, String>,
    ) -> Result<T, String> {
        let open = || {
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
                .open(&self.device_path)
                .map_err(|e| {
                    format!(
                        "open failed for reading/writing: {e}; check the cable and dialout group access"
                    )
                })?;
            configure_serial(&file).map_err(|e| format!("configure failed: {e}"))?;
            Ok::<_, String>(SerialLink {
                file,
                pending: Vec::new(),
                #[cfg(target_os = "linux")]
                startup_pending: matches!(usb_identity_from_sysfs(Path::new("/sys/class/tty"), Path::new(&self.device_path)), Some((vendor, product)) if vendor == "1d50" && product == "6197"),
                #[cfg(not(target_os = "linux"))]
                startup_pending: false,
            })
        };
        let run = || {
            if self.ui_tick_sink.is_none() {
                let mut link = open()?;
                return exchange(&mut link.file, &mut link.pending, &mut link.startup_pending);
            }
            // Keep the tty and partial line between short observation windows.
            // Explicit exchanges still flush both kernel and user-space buffers.
            let mut shared = self.ui_link.lock().map_err(|_| "serial link poisoned")?;
            if shared.is_none() {
                *shared = Some(open()?);
            }
            let link = shared.as_mut().expect("serial link opened above");
            let result = exchange(&mut link.file, &mut link.pending, &mut link.startup_pending);
            if result.is_err() {
                *shared = None;
            }
            result
        };
        run().map_err(|e| {
            let error = format!("FAIL-CLOSED: Dabao USB-CDC '{}': {e}", self.device_path);
            #[cfg(target_os = "linux")]
            if let Some(hint) = detect_boot1_hint_from_sysfs(
                Path::new("/sys/class/tty"),
                Path::new(&self.device_path),
            ) {
                return format!("{error} | {hint}");
            }
            error
        })
    }

    #[cfg(unix)]
    fn ping_serial(
        &self,
        serial: &mut File,
        pending: &mut Vec<u8>,
        startup_pending: &mut bool,
    ) -> Result<HeartbeatPong, String> {
        let ping = WireFrame::Ping(HeartbeatPing {
            v: PROTOCOL_VERSION,
            ts_ms: now_ms(),
        });
        let WireFrame::Pong(pong) = exchange_serial_frame(
            serial,
            pending,
            &ping,
            self.timeout_ms,
            self.ui_tick_sink.as_deref(),
            std::mem::take(startup_pending),
        )?
        else {
            return Err("expected a Pong frame".into());
        };
        Ok(pong)
    }
}

impl SignetTransport for UsbSerialTransport {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        self.expected_pubkey.as_deref()
    }

    #[cfg(unix)]
    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        self.with_serial(|serial, pending, startup| self.ping_serial(serial, pending, startup))
    }

    #[cfg(not(unix))]
    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        Err("FAIL-CLOSED: Dabao USB-CDC requires Unix serial support".into())
    }

    #[cfg(unix)]
    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        self.with_serial(|serial, pending, startup| {
            // Keep the link open across both frames. The vault owns the stop-switch decision.
            self.ping_serial(serial, pending, startup)
                .map_err(|e| format!("heartbeat failed: {e}"))?;
            let timeout_ms = req
                .ttl_ms
                .min(self.approval_timeout_ms)
                // The device starts its review clock after receiving the full
                // challenge. Leave time to send it and receive the decision.
                .saturating_add(self.timeout_ms);
            let challenge = WireFrame::Challenge(req.clone());
            let WireFrame::Receipt(receipt) = exchange_serial_frame(
                serial,
                pending,
                &challenge,
                timeout_ms,
                self.ui_tick_sink.as_deref(),
                false,
            )?
            else {
                return Err("expected a Receipt frame".into());
            };
            Ok(receipt)
        })
    }

    #[cfg(not(unix))]
    fn request_approval(&mut self, _req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        Err("FAIL-CLOSED: Dabao USB-CDC requires Unix serial support".into())
    }
}

#[cfg(unix)]
fn configure_serial(serial: &File) -> io::Result<()> {
    let fd = serial.as_raw_fd();
    let mut settings = std::mem::MaybeUninit::uninit();
    // The File owns fd, and tcgetattr initializes settings on success.
    if unsafe { libc::tcgetattr(fd, settings.as_mut_ptr()) } == -1 {
        return Err(io::Error::last_os_error());
    }
    let mut settings = unsafe { settings.assume_init() };
    unsafe { libc::cfmakeraw(&mut settings) };
    settings.c_cflag &= !(libc::CSIZE | libc::PARENB | libc::CSTOPB);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    {
        settings.c_cflag &= !libc::CRTSCTS;
    }
    settings.c_cflag |= libc::CS8 | libc::CLOCAL | libc::CREAD;
    settings.c_iflag &= !(libc::IXON | libc::IXOFF | libc::IXANY);
    // Each call uses the initialized settings for a live serial descriptor.
    if unsafe { libc::cfsetispeed(&mut settings, libc::B115200) } == -1
        || unsafe { libc::cfsetospeed(&mut settings, libc::B115200) } == -1
        || unsafe { libc::tcsetattr(fd, libc::TCSANOW, &settings) } == -1
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
fn exchange_serial_frame(
    serial: &mut File,
    rx_buf: &mut Vec<u8>,
    frame: &WireFrame,
    timeout_ms: u64,
    ui_tick_sink: Option<&(dyn Fn(UiTick) + Send + Sync)>,
    startup_pending: bool,
) -> Result<WireFrame, String> {
    let request = UsbSerialTransport::encode_ndjson_frame(frame)?;
    let deadline = Instant::now()
        .checked_add(Duration::from_millis(timeout_ms))
        .ok_or("serial timeout is too large")?;
    // Fresh Xous CDC opens can release a backlog of telemetry. Drain raw bytes
    // for a bounded interval without trusting pre-request frames as replies.
    // Short custom deadlines retain their previous behavior.
    if startup_pending && timeout_ms >= 3_000 {
        let drain_deadline = Instant::now() + Duration::from_millis(2_200);
        let mut chunk = [0; 4096];
        loop {
            match wait_for_serial(serial, libc::POLLIN, drain_deadline) {
                Ok(()) => match serial.read(&mut chunk) {
                    Ok(0) => return Err("read failed: serial EOF".into()),
                    Ok(_) => {}
                    Err(e)
                        if matches!(
                            e.kind(),
                            io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                        ) => {}
                    Err(e) => return Err(format!("read failed: {e}")),
                },
                Err(e) if e.kind() == io::ErrorKind::TimedOut => break,
                Err(e) => return Err(format!("read failed: {e}")),
            }
        }
    }
    // Flush unread tty input before sending so a queued reply cannot satisfy this exchange.
    if unsafe { libc::tcflush(serial.as_raw_fd(), libc::TCIFLUSH) } == -1 {
        return Err(format!("drain failed: {}", io::Error::last_os_error()));
    }
    write_all_deadline(serial, &request, deadline).map_err(|e| format!("write failed: {e}"))?;
    rx_buf.clear();
    let mut skipped_tail_bytes = 0;
    loop {
        let line = read_line_deadline(serial, rx_buf, deadline)
            .map_err(|e| format!("read failed: {e}"))?;
        let line = std::str::from_utf8(&line).map_err(|e| format!("invalid frame UTF-8: {e}"))?;
        match UsbSerialTransport::decode_ndjson_frame(line) {
            Ok(WireFrame::UiTick(tick)) => {
                if let Some(sink) = ui_tick_sink {
                    sink(tick);
                }
            }
            Ok(other) => return Ok(other),
            Err(err) => {
                // TCIFLUSH can cut an unsolicited ui_tick mid-line. Dabao also
                // emitted duplicate tail fragments when its CDC port reopened.
                // Bound recovery without overlooking a malformed JSON object.
                let trimmed = line.trim_start();
                if !trimmed.starts_with('{') && skipped_tail_bytes + line.len() <= MAX_FRAME_BYTES {
                    skipped_tail_bytes += line.len();
                    continue;
                }
                return Err(err);
            }
        }
    }
}

#[cfg(unix)]
fn wait_for_serial(serial: &File, events: libc::c_short, deadline: Instant) -> io::Result<()> {
    let mut descriptor = libc::pollfd {
        fd: serial.as_raw_fd(),
        events,
        revents: 0,
    };
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "serial timeout"));
        }
        let timeout_ms = remaining.as_nanos().div_ceil(1_000_000);
        let timeout_ms = timeout_ms.min(libc::c_int::MAX as u128) as libc::c_int;
        // poll reads and writes one initialized pollfd for the lifetime of this call.
        match unsafe { libc::poll(&mut descriptor, 1, timeout_ms) } {
            -1 => {
                let error = io::Error::last_os_error();
                if error.kind() != io::ErrorKind::Interrupted {
                    return Err(error);
                }
            }
            0 => continue,
            _ => {
                if descriptor.revents & libc::POLLHUP != 0 {
                    return Err(io::Error::new(io::ErrorKind::BrokenPipe, "serial hangup"));
                }
                if descriptor.revents & (libc::POLLERR | libc::POLLNVAL) != 0 {
                    return Err(io::Error::other("serial poll reported a device error"));
                }
                if descriptor.revents & events != 0 && Instant::now() < deadline {
                    return Ok(());
                }
            }
        }
    }
}

#[cfg(unix)]
fn write_all_deadline(serial: &mut File, mut request: &[u8], deadline: Instant) -> io::Result<()> {
    // Keep a complete heartbeat in one short write. On Dabao, split Pings
    // intermittently went unanswered while OLED telemetry was active.
    // Continue pacing larger frames for the single shared Xous RX buffer.
    const USB_CDC_SHORT_PACKET: usize = 64;
    const USB_CDC_PACED_CHUNK: usize = 32;
    const USB_CDC_CHUNK_GAP: Duration = Duration::from_millis(5);
    let chunk_size = if request.len() <= USB_CDC_SHORT_PACKET {
        USB_CDC_SHORT_PACKET
    } else {
        USB_CDC_PACED_CHUNK
    };
    while !request.is_empty() {
        wait_for_serial(serial, libc::POLLOUT, deadline)?;
        let chunk = &request[..request.len().min(chunk_size)];
        match serial.write(chunk) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(count) => {
                request = &request[count..];
                if !request.is_empty() {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    if remaining.is_zero() {
                        return Err(io::Error::new(io::ErrorKind::TimedOut, "serial timeout"));
                    }
                    std::thread::sleep(USB_CDC_CHUNK_GAP.min(remaining));
                }
            }
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

#[cfg(unix)]
fn read_line_deadline(
    serial: &mut File,
    rx_buf: &mut Vec<u8>,
    deadline: Instant,
) -> io::Result<Vec<u8>> {
    let mut chunk = [0; 512];
    loop {
        // A telemetry flood can keep complete lines in the userspace buffer.
        // Honor the same exchange deadline even when poll() is unnecessary.
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "serial timeout"));
        }
        if let Some(newline) = rx_buf.iter().position(|byte| *byte == b'\n') {
            let line_len = newline + 1;
            if line_len > MAX_FRAME_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "incoming frame exceeds MAX_FRAME_BYTES",
                ));
            }
            let rest = rx_buf.split_off(line_len);
            let line = std::mem::replace(rx_buf, rest);
            return Ok(line);
        }
        if rx_buf.len() >= MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incoming frame exceeds MAX_FRAME_BYTES",
            ));
        }
        wait_for_serial(serial, libc::POLLIN, deadline)?;
        let count = match serial.read(&mut chunk) {
            Ok(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "serial EOF")),
            Ok(count) => count,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::Interrupted | io::ErrorKind::WouldBlock
                ) =>
            {
                continue
            }
            Err(error) => return Err(error),
        };
        rx_buf.extend_from_slice(&chunk[..count]);
        if !rx_buf.contains(&b'\n') && rx_buf.len() >= MAX_FRAME_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "incoming frame exceeds MAX_FRAME_BYTES",
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    struct SysfsFixture(std::path::PathBuf);

    #[cfg(target_os = "linux")]
    impl SysfsFixture {
        fn new(product: &str) -> Self {
            let root = std::env::temp_dir().join(format!(
                "signet-sysfs-{}-{:016x}",
                std::process::id(),
                rand::random::<u64>()
            ));
            let interface = root.join("devices/usb/interface");
            std::fs::create_dir_all(&interface).unwrap();
            std::fs::create_dir_all(root.join("tty/ttyACM0")).unwrap();
            std::fs::create_dir_all(root.join("dev")).unwrap();
            std::fs::write(root.join("dev/ttyACM0"), b"").unwrap();
            std::os::unix::fs::symlink(&interface, root.join("tty/ttyACM0/device")).unwrap();
            std::fs::write(root.join("devices/usb/idVendor"), " 1D50\n").unwrap();
            std::fs::write(root.join("devices/usb/idProduct"), product).unwrap();
            Self(root)
        }

        fn dev_tty(&self) -> std::path::PathBuf {
            self.0.join("dev/ttyACM0")
        }

        fn hint_path(&self, device: &Path) -> Option<&'static str> {
            detect_boot1_hint_from_sysfs(&self.0.join("tty"), device)
        }
    }

    #[cfg(target_os = "linux")]
    impl Drop for SysfsFixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn boot1_hint_follows_sysfs_symlink_and_includes_recovery() {
        let sysfs = SysfsFixture::new(" 6196\n");
        let abs_alias = sysfs.0.join("dev/signet-dabao");
        let rel_alias = sysfs.0.join("dev/signet-rel");
        std::os::unix::fs::symlink(sysfs.dev_tty(), &abs_alias).unwrap();
        std::os::unix::fs::symlink("ttyACM0", &rel_alias).unwrap();
        for target in [sysfs.dev_tty(), abs_alias, rel_alias] {
            let hint = sysfs.hint_path(&target).unwrap();
            for expected in [
                "1d50:6196",
                "boot1 bootloader",
                "1d50:6197",
                "unmount BAOCHIP",
                "PROG",
                "sudo usbreset 1d50:6196",
                "ARMED",
            ] {
                assert!(hint.contains(expected), "{hint}");
            }
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn xous_and_other_usb_devices_have_no_boot1_hint() {
        let sysfs = SysfsFixture::new("6197\n");
        assert_eq!(sysfs.hint_path(&sysfs.dev_tty()), None);
        std::fs::write(sysfs.0.join("devices/usb/idVendor"), "ffff\n").unwrap();
        std::fs::write(sysfs.0.join("devices/usb/idProduct"), "6196\n").unwrap();
        assert_eq!(sysfs.hint_path(&sysfs.dev_tty()), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn missing_or_non_tty_sysfs_paths_have_no_boot1_hint() {
        let sysfs = SysfsFixture::new("6196\n");
        let dangling = sysfs.0.join("dev/dangling-dabao");
        std::os::unix::fs::symlink(sysfs.0.join("dev/does-not-exist"), &dangling).unwrap();
        let nonexistent_same_name = sysfs.0.join("missing/ttyACM0");
        for device in [
            Path::new("/dev/missing"),
            Path::new("/dev/pts/12345"),
            Path::new("/"),
            dangling.as_path(),
            nonexistent_same_name.as_path(),
        ] {
            assert_eq!(sysfs.hint_path(device), None, "{device:?}");
        }
        std::fs::remove_file(sysfs.0.join("devices/usb/idProduct")).unwrap();
        assert_eq!(sysfs.hint_path(&sysfs.dev_tty()), None);
    }

    #[test]
    fn render_handles_multibyte_text_and_hides_terminal_controls() {
        let session = FrictionSession::new(RiskTier::T1, true, 1, None, &[0; 32]);
        let summary = format!("{}ａｂｃｄ\x1b[31m", "é".repeat(34));
        let mut out = Vec::new();
        render_oled_frame(&mut out, &session, &[summary], 0).unwrap();
        let rendered = String::from_utf8(out).unwrap();
        assert!(rendered.contains(&format!("{}...", "é".repeat(34))));

        let mut out = Vec::new();
        render_oled_frame(&mut out, &session, &["\x1b[31m\r".into()], 0).unwrap();
        let rendered = String::from_utf8(out).unwrap();
        assert!(rendered.contains("�[31m�"));
        assert!(!rendered.contains("\x1b[31m"));
    }

    #[cfg(unix)]
    #[test]
    fn buffered_frame_cannot_outlive_exchange_deadline() {
        let mut serial = File::open("/dev/null").unwrap();
        let mut pending = b"{\"frame\":\"pong\"}\n".to_vec();
        let deadline = Instant::now() - Duration::from_millis(1);
        let error = read_line_deadline(&mut serial, &mut pending, deadline).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(!pending.is_empty());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn startup_drain_discards_oversized_stale_bytes_before_ping() {
        use std::os::fd::FromRawFd;

        let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
        assert!(fd >= 0);
        assert_eq!(unsafe { libc::grantpt(fd) }, 0);
        assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
        let master = unsafe { File::from_raw_fd(fd) };
        let mut name = [0i8; 128];
        assert_eq!(
            unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
            0
        );
        let path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
            .to_str()
            .unwrap();
        let mut slave = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_NOCTTY | libc::O_NONBLOCK)
            .open(path)
            .unwrap();
        configure_serial(&slave).unwrap();
        let _keep_master = master.try_clone().unwrap();
        let peer = std::thread::spawn(move || {
            let mut writer = master.try_clone().unwrap();
            writer.write_all(&vec![b'x'; MAX_FRAME_BYTES * 2]).unwrap();
            writer.write_all(b"\n{\"frame\":\"pong\",\"v\":1,\"armed\":true,\"cumulative_spent_micro_usdc\":0,\"device_ts_ms\":1}\n").unwrap();
            let mut reader = BufReader::new(master);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(matches!(
                UsbSerialTransport::decode_ndjson_frame(&line).unwrap(),
                WireFrame::Ping(_)
            ));
            writer.write_all(b"{\"frame\":\"pong\",\"v\":1,\"armed\":true,\"cumulative_spent_micro_usdc\":0,\"device_ts_ms\":2}\n").unwrap();
        });
        let start = Instant::now();
        let result = exchange_serial_frame(
            &mut slave,
            &mut Vec::new(),
            &WireFrame::Ping(HeartbeatPing {
                v: PROTOCOL_VERSION,
                ts_ms: 42,
            }),
            3_000,
            None,
            true,
        )
        .unwrap();
        assert!(start.elapsed() >= Duration::from_millis(2_200));
        assert!(matches!(result, WireFrame::Pong(pong) if pong.device_ts_ms == 2));
        peer.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn usb_serial_forwards_interleaved_ui_ticks_without_dropping_pong() {
        use std::os::fd::FromRawFd;
        use std::sync::Mutex;

        let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
        assert!(fd >= 0);
        let mut master = unsafe { File::from_raw_fd(fd) };
        assert_eq!(unsafe { libc::grantpt(fd) }, 0);
        assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
        let mut name = [0i8; 128];
        assert_eq!(
            unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
            0
        );
        let slave_path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
            .to_str()
            .unwrap()
            .to_owned();
        let _keep_slave = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&slave_path)
            .unwrap();

        let peer_master = master.try_clone().unwrap();
        let peer = std::thread::spawn(move || {
            let mut reader = BufReader::new(peer_master.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut writer = peer_master;
            let combined = concat!(
                r#"{"frame":"ui_tick","v":1,"state":"review","scroll_idx":1,"scroll_total":3,"armed":true,"anim_frame":2,"dial_delta":1}"#,
                "\n",
                r#"{"frame":"ui_tick","v":1,"state":"t3_escalation","scroll_idx":2,"scroll_total":3,"armed":true,"anim_frame":1,"dial_delta":1}"#,
                "\n",
                r#"{"frame":"pong","v":1,"armed":true,"cumulative_spent_micro_usdc":50000,"device_ts_ms":99}"#,
                "\n"
            );
            writer.write_all(combined.as_bytes()).unwrap();
            writer.flush().unwrap();
        });

        let seen = Arc::new(Mutex::new(Vec::<UiTick>::new()));
        let seen_sink = seen.clone();
        let mut transport = UsbSerialTransport::new(slave_path)
            .with_timeout_ms(2_000)
            .with_ui_tick_sink(Arc::new(move |tick| {
                seen_sink.lock().unwrap().push(tick);
            }));

        let pong = transport.ping().unwrap();
        peer.join().unwrap();

        let frame = "5a".repeat(signet_proto::oled_scene::FB_LEN);
        let mut tick = seen.lock().unwrap()[0].clone();
        tick.oled_frame = Some(frame.clone());
        let wire = UsbSerialTransport::encode_ndjson_frame(&WireFrame::UiTick(tick)).unwrap();
        let (prefix, suffix) = wire.split_at(1_100);
        master.write_all(prefix).unwrap();
        assert_eq!(transport.drain_ui_ticks(20).unwrap(), 0);
        master.write_all(suffix).unwrap();
        assert_eq!(transport.drain_ui_ticks(20).unwrap(), 1);

        assert!(pong.armed);
        assert_eq!(pong.cumulative_spent_micro_usdc, 50_000);
        let ticks = seen.lock().unwrap();
        assert_eq!(ticks.len(), 3);
        assert_eq!(ticks[0].state, "review");
        assert_eq!(ticks[0].scroll_idx, 1);
        assert_eq!(ticks[1].state, "t3_escalation");
        assert_eq!(ticks[1].scroll_idx, 2);
        assert_eq!(ticks[2].oled_frame.as_deref(), Some(frame.as_str()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn usb_serial_resyncs_flushed_tick_tails_and_still_rejects_malformed_json() {
        use std::os::fd::FromRawFd;

        let open_pty = || {
            let fd = unsafe { libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC) };
            assert!(fd >= 0);
            let master = unsafe { File::from_raw_fd(fd) };
            assert_eq!(unsafe { libc::grantpt(fd) }, 0);
            assert_eq!(unsafe { libc::unlockpt(fd) }, 0);
            let mut name = [0i8; 128];
            assert_eq!(
                unsafe { libc::ptsname_r(fd, name.as_mut_ptr(), name.len()) },
                0
            );
            let slave_path = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }
                .to_str()
                .unwrap()
                .to_owned();
            let keep_slave = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&slave_path)
                .unwrap();
            (master, keep_slave, slave_path)
        };

        // A duplicated mid-line tail left by the CDC endpoint must not hide a valid Pong.
        let (master, _slave, slave_path) = open_pty();
        let peer_master = master.try_clone().unwrap();
        let peer = std::thread::spawn(move || {
            let mut reader = BufReader::new(peer_master.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut writer = peer_master;
            let payload = concat!(
                r#""armed":true,"anim_frame":1}"#,
                "\n",
                r#"080808080808","ok_pressed":false,"deny_pressed":false}"#,
                "\n",
                r#"{"frame":"pong","v":1,"armed":true,"cumulative_spent_micro_usdc":10000,"device_ts_ms":7}"#,
                "\n"
            );
            writer.write_all(payload.as_bytes()).unwrap();
            writer.flush().unwrap();
        });
        let mut transport = UsbSerialTransport::new(slave_path).with_timeout_ms(2_000);
        let pong = transport.ping().unwrap();
        peer.join().unwrap();
        drop(master);
        assert!(pong.armed);
        assert_eq!(pong.cumulative_spent_micro_usdc, 10_000);

        // 2. A malformed JSON object starting with '{' still fails closed immediately.
        let (master2, _slave2, slave_path2) = open_pty();
        let peer_master2 = master2.try_clone().unwrap();
        let peer2 = std::thread::spawn(move || {
            let mut reader = BufReader::new(peer_master2.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let mut writer = peer_master2;
            writer
                .write_all(b"{\"frame\":\"pong\",\"bad\":}\n")
                .unwrap();
            writer.flush().unwrap();
        });
        let mut transport2 = UsbSerialTransport::new(slave_path2).with_timeout_ms(2_000);
        assert!(transport2.ping().is_err());
        peer2.join().unwrap();
        drop(master2);
    }
}
