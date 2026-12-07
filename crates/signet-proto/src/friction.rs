use crate::{eip3009::keccak256, types::RiskTier};

/// 16-symbol uppercase hex alphabet dialed on the ALPS rotary encoder for T3 codes.
pub const HEX_ALPHABET: [u8; 16] = *b"0123456789ABCDEF";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrictionInput {
    /// Signed detent delta from BIO quadrature decoder (`+1` CW, `-1` CCW).
    RotaryDelta(i8),
    /// Short tap on `OK` button.
    PressOk,
    /// Deliberate hold on `OK` button (required to commit T2).
    HoldOk,
    /// Press on `DENY` button.
    PressDeny,
    /// Press on `DENY` + Speak-to-Steer request.
    PressDenyVoiceSteer,
    /// Physical red-cap stop-switch state change.
    SetArmed(bool),
    /// Link/session timeout (>3s heartbeat loss or challenge expiry).
    TickTimeout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrictionStatus {
    AutoApproved,
    AwaitingInput,
    Approved,
    Denied { request_voice_steer: bool },
    KillSwitch,
    TimedOut,
}

/// Deterministic physical design-friction state machine shared by Dabao firmware
/// and the interactive host simulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrictionSession {
    tier: RiskTier,
    armed: bool,
    total_lines: usize,
    scroll_pos: usize,
    max_seen_line: usize,
    confirm_code: [u8; 2],
    dialed_code: [Option<u8>; 2],
    dial_index: usize,
    dial_cursor: u8,
    wrong_code_attempts: u8,
    status: FrictionStatus,
}

impl FrictionSession {
    /// Creates a session with an uppercase hex confirmation code. An absent or
    /// invalid code uses the first byte of `keccak256(fallback_seed)` in hex.
    pub fn new(
        tier: RiskTier,
        armed: bool,
        total_lines: usize,
        confirm_code: Option<&str>,
        fallback_seed: &[u8; 32],
    ) -> Self {
        let parsed_code = parse_confirm_code(confirm_code, fallback_seed);
        let status = if !armed {
            FrictionStatus::KillSwitch
        } else if tier == RiskTier::T0 {
            FrictionStatus::AutoApproved
        } else {
            FrictionStatus::AwaitingInput
        };

        Self {
            tier,
            armed,
            total_lines,
            scroll_pos: 0,
            max_seen_line: 0,
            confirm_code: parsed_code,
            dialed_code: [None, None],
            dial_index: 0,
            dial_cursor: 0,
            wrong_code_attempts: 0,
            status,
        }
    }

    pub fn tier(&self) -> RiskTier {
        self.tier
    }

    pub fn status(&self) -> FrictionStatus {
        self.status
    }

    pub fn is_armed(&self) -> bool {
        self.armed
    }

    pub fn scroll_pos(&self) -> usize {
        self.scroll_pos
    }

    pub fn total_lines(&self) -> usize {
        self.total_lines
    }

    pub fn scrolled_to_end(&self) -> bool {
        self.max_seen_line == self.total_lines.saturating_sub(1)
    }

    pub fn confirm_code(&self) -> [u8; 2] {
        self.confirm_code
    }

    pub fn current_dial_char(&self) -> char {
        HEX_ALPHABET[(self.dial_cursor as usize) % HEX_ALPHABET.len()] as char
    }

    pub fn dialed_code(&self) -> [Option<char>; 2] {
        [
            self.dialed_code[0].map(|b| b as char),
            self.dialed_code[1].map(|b| b as char),
        ]
    }

    pub fn dial_index(&self) -> usize {
        self.dial_index
    }

    pub fn wrong_code_attempts(&self) -> u8 {
        self.wrong_code_attempts
    }

    pub fn is_terminal(&self) -> bool {
        !matches!(self.status, FrictionStatus::AwaitingInput)
    }

    pub fn handle_input(&mut self, input: FrictionInput) -> FrictionStatus {
        // Disarming cancels an active prompt or an automatic approval before commit.
        if let FrictionInput::SetArmed(armed) = input {
            self.armed = armed;
            if !armed
                && matches!(
                    self.status,
                    FrictionStatus::AwaitingInput | FrictionStatus::AutoApproved
                )
            {
                self.status = FrictionStatus::KillSwitch;
            }
            return self.status;
        }

        if self.is_terminal() {
            return self.status;
        }

        if !self.armed {
            self.status = FrictionStatus::KillSwitch;
            return self.status;
        }

        match input {
            FrictionInput::TickTimeout => {
                self.status = FrictionStatus::TimedOut;
            }
            FrictionInput::PressDeny => {
                self.status = FrictionStatus::Denied {
                    request_voice_steer: false,
                };
            }
            FrictionInput::PressDenyVoiceSteer => {
                self.status = FrictionStatus::Denied {
                    request_voice_steer: true,
                };
            }
            FrictionInput::RotaryDelta(delta) => {
                self.handle_rotary(delta);
            }
            FrictionInput::PressOk => {
                self.handle_ok(false);
            }
            FrictionInput::HoldOk => {
                self.handle_ok(true);
            }
            FrictionInput::SetArmed(_) => unreachable!(),
        }

        self.status
    }

    fn handle_rotary(&mut self, delta: i8) {
        if self.tier == RiskTier::T3 && self.scrolled_to_end() {
            let len = HEX_ALPHABET.len() as i16;
            let next = (self.dial_cursor as i16 + delta as i16).rem_euclid(len);
            self.dial_cursor = next as u8;
        } else {
            self.advance_scroll(delta);
        }
    }

    fn advance_scroll(&mut self, delta: i8) {
        let step = isize::from(delta.clamp(-1, 1));
        self.scroll_pos = self
            .scroll_pos
            .saturating_add_signed(step)
            .min(self.total_lines.saturating_sub(1));
        self.max_seen_line = self.max_seen_line.max(self.scroll_pos);
    }

    fn handle_ok(&mut self, is_hold: bool) {
        match self.tier {
            RiskTier::T0 => {
                self.status = FrictionStatus::AutoApproved;
            }
            RiskTier::T1 => {
                // Single tap or hold approves T1.
                self.status = FrictionStatus::Approved;
            }
            RiskTier::T2 => {
                // OK is locked until all summary lines have been scrolled, AND requires HoldOk.
                if self.scrolled_to_end() && is_hold {
                    self.status = FrictionStatus::Approved;
                }
            }
            RiskTier::T3 => {
                // Cannot dial or commit until fully scrolled and armed.
                if !self.scrolled_to_end() || !self.armed {
                    return;
                }
                if self.dial_index < 2 {
                    let chosen = HEX_ALPHABET[self.dial_cursor as usize];
                    self.dialed_code[self.dial_index] = Some(chosen);
                    self.dial_index += 1;
                } else if self.dialed_code
                    == [Some(self.confirm_code[0]), Some(self.confirm_code[1])]
                {
                    self.status = FrictionStatus::Approved;
                } else {
                    // Mismatched confirmation code: reset dial buffer so user must retry cleanly.
                    self.wrong_code_attempts = self.wrong_code_attempts.saturating_add(1);
                    self.dialed_code = [None, None];
                    self.dial_index = 0;
                    self.dial_cursor = 0;
                }
            }
        }
    }
}

fn parse_confirm_code(raw: Option<&str>, fallback_seed: &[u8; 32]) -> [u8; 2] {
    if let Some([a, b]) = raw.map(str::as_bytes) {
        if HEX_ALPHABET.contains(a) && HEX_ALPHABET.contains(b) {
            return [*a, *b];
        }
    }
    let byte = keccak256(fallback_seed)[0];
    [
        HEX_ALPHABET[(byte >> 4) as usize],
        HEX_ALPHABET[(byte & 0x0f) as usize],
    ]
}
