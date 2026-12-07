use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossterm::event::{self, Event, KeyCode};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use signet_proto::{
    canonical_receipt_digest, signing_digest, ActionKind, ChallengeRequest, Decision,
    EscalationReason, FrictionInput, FrictionSession, FrictionStatus, HeartbeatPing, HeartbeatPong,
    PolicyConfig, PolicyRejection, PolicyState, RiskTier, SignedReceipt, WireFrame,
    HEARTBEAT_TIMEOUT_MS, MAX_FRAME_BYTES, PROTOCOL_VERSION,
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

    fn build_display_lines(req: &ChallengeRequest, reason: EscalationReason) -> Vec<String> {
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
            verdict.effective_tier,
            decision,
            request_voice_steer,
            voice_note,
            on_device_digest,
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

/// NDJSON-over-USB-CDC transport stub targeting real CrossBar Dabao hardware (`signet-comms`).
///
/// Swapping from `MockTuiTransport` to physical Dabao requires opening the USB-CDC
/// device node (e.g. `/dev/ttyACM0`) and streaming newline-delimited `WireFrame` JSON
/// with strict `HEARTBEAT_TIMEOUT_MS` (3000 ms) fail-closed enforcement.
#[derive(Debug, Clone)]
pub struct UsbSerialTransport {
    pub device_path: String,
    pub timeout_ms: u64,
    expected_pubkey: Option<Vec<u8>>,
}

impl UsbSerialTransport {
    pub fn new(device_path: impl Into<String>) -> Self {
        Self {
            device_path: device_path.into(),
            timeout_ms: HEARTBEAT_TIMEOUT_MS,
            expected_pubkey: None,
        }
    }

    pub fn with_expected_pubkey(mut self, expected_pubkey: Vec<u8>) -> Self {
        self.expected_pubkey = Some(expected_pubkey);
        self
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
        };
        if version != PROTOCOL_VERSION {
            return Err(format!("unsupported frame protocol version {version}"));
        }
        Ok(())
    }
}

impl SignetTransport for UsbSerialTransport {
    fn expected_pubkey(&self) -> Option<&[u8]> {
        self.expected_pubkey.as_deref()
    }

    fn ping(&mut self) -> Result<HeartbeatPong, String> {
        let _wire = Self::encode_ndjson_frame(&WireFrame::Ping(HeartbeatPing {
            v: PROTOCOL_VERSION,
            ts_ms: now_ms(),
        }))?;
        Err(format!(
            "FAIL-CLOSED: Dabao USB-CDC device '{}' not attached (timeout {} ms)",
            self.device_path, self.timeout_ms
        ))
    }

    fn request_approval(&mut self, req: &ChallengeRequest) -> Result<SignedReceipt, String> {
        let _wire = Self::encode_ndjson_frame(&WireFrame::Challenge(req.clone()))?;
        Err(format!(
            "FAIL-CLOSED: Dabao USB-CDC device '{}' not attached (timeout {} ms)",
            self.device_path, self.timeout_ms
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
