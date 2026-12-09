#[cfg(feature = "hw-controls")]
#[path = "../../buttons-piezo-smoke/src/controls.rs"]
mod buttons;
#[cfg(feature = "hw-controls")]
#[path = "../../encoder-switch-smoke/src/controls.rs"]
mod encoder;

use signet_proto::{ChallengeRequest, FrictionInput, FrictionSession};
use ticktimer::Ticktimer;

#[cfg(feature = "hw-controls")]
use signet_proto::RiskTier;

pub struct Hardware {
    #[cfg(feature = "hw-controls")]
    stop: encoder::StopSwitch,
    #[cfg(feature = "hw-controls")]
    buttons: buttons::Buttons,
    #[cfg(feature = "hw-controls")]
    encoder: encoder::Encoder,
    #[cfg(feature = "hw-oled")]
    display: Option<signet_oled::Ssd1309>,
}

impl Hardware {
    pub fn new(_tt: &Ticktimer) -> Self {
        #[cfg(any(feature = "hw-oled", feature = "hw-controls"))]
        {
            #[cfg(feature = "hw-oled")]
            signet_oled::wait_for_hal();
            #[cfg(all(feature = "hw-controls", not(feature = "hw-oled")))]
            {
                let xns = xous_names::XousNames::new().unwrap();
                let _ = xns
                    .request_connection_blocking(bao1x_api::SERVER_NAME_BAO1X_HAL)
                    .expect("signet-vault: bao1x-hal-service unavailable");
            }
            bao1x_hal_service::Hal::new().set_preemption(true);
        }

        #[cfg(feature = "hw-controls")]
        let stop = encoder::StopSwitch::new();
        #[cfg(feature = "hw-oled")]
        let display = match signet_oled::Ssd1309::init(_tt).and_then(|mut oled| {
            oled.render_boot()?;
            Ok(oled)
        }) {
            Ok(oled) => Some(oled),
            Err(err) => {
                log::error!("signet-vault: OLED initialization failed: {err:?}");
                None
            }
        };
        Self {
            #[cfg(feature = "hw-controls")]
            stop,
            #[cfg(feature = "hw-controls")]
            buttons: buttons::Buttons::new(_tt),
            #[cfg(feature = "hw-controls")]
            encoder: encoder::Encoder::new(),
            #[cfg(feature = "hw-oled")]
            display,
        }
    }

    pub fn read_hardware_stop_switch_armed(&self) -> bool {
        #[cfg(feature = "hw-controls")]
        return self.stop.armed();

        #[cfg(not(feature = "hw-controls"))]
        cfg!(feature = "dev-sim-armed")
    }

    #[cfg(feature = "hw-oled")]
    pub fn has_display(&self) -> bool {
        self.display.is_some()
    }

    #[cfg(feature = "hw-oled")]
    pub fn update_display(
        &mut self,
        draw: impl FnOnce(&mut signet_oled::Ssd1309) -> Result<(), xous::Error>,
    ) -> bool {
        let Some(display) = &mut self.display else {
            return false;
        };
        match draw(display) {
            Ok(()) => true,
            Err(err) => {
                log::error!("signet-vault: OLED transfer failed: {err:?}");
                self.display = None;
                false
            }
        }
    }

    #[cfg(not(feature = "hw-controls"))]
    pub fn run_physical_friction_prompt(
        &mut self,
        session: &mut FrictionSession,
        _pages: &[String],
        _tt: &Ticktimer,
        _deadline_ms: u64,
    ) {
        session.handle_input(FrictionInput::PressDeny);
    }

    #[cfg(feature = "hw-controls")]
    fn show_prompt(&mut self, session: &FrictionSession, pages: &[String]) -> bool {
        let page = session.scroll_pos();
        self.update_display(|oled| {
            oled.render_challenge(
                session.tier().as_str(),
                session.is_armed(),
                page,
                session.total_lines(),
                pages.get(page).map_or("", String::as_str),
                session.scrolled_to_end(),
                session.confirm_code(),
                session.dialed_code(),
                session.current_dial_char(),
            )
        })
    }

    #[cfg(feature = "hw-controls")]
    pub fn run_physical_friction_prompt(
        &mut self,
        session: &mut FrictionSession,
        pages: &[String],
        tt: &Ticktimer,
        deadline_ms: u64,
    ) {
        use buttons::ButtonEvent;

        if !self.show_prompt(session, pages) {
            session.handle_input(FrictionInput::PressDeny);
            return;
        }

        // Drop queued idle detents before making the first review page active.
        while self.encoder.poll().is_some() {
            if tt.elapsed_ms() > deadline_ms {
                session.handle_input(FrictionInput::TickTimeout);
                return;
            }
        }
        let mut states = self.buttons.start_tracking(tt.elapsed_ms());
        let mut ok_after_review = false;
        while !session.is_terminal() {
            if !self.read_hardware_stop_switch_armed() {
                session.handle_input(FrictionInput::SetArmed(false));
                break;
            }
            let now_ms = tt.elapsed_ms();
            if now_ms > deadline_ms {
                session.handle_input(FrictionInput::TickTimeout);
                break;
            }
            if self.buttons.deny_pressed() {
                session.handle_input(FrictionInput::PressDeny);
                self.buttons.chirp(true, false);
                break;
            }

            let (ok, deny) = self.buttons.poll(&mut states, now_ms);
            if deny == Some(ButtonEvent::Press) {
                session.handle_input(FrictionInput::PressDeny);
                self.buttons.chirp(true, false);
                break;
            }
            match ok {
                Some(ButtonEvent::Press) => {
                    ok_after_review = session.tier() == RiskTier::T1 || session.scrolled_to_end();
                    self.buttons.chirp(false, false);
                }
                Some(ButtonEvent::Hold) if ok_after_review => {
                    session.handle_input(FrictionInput::HoldOk);
                    self.buttons.chirp(false, true);
                }
                Some(ButtonEvent::Release { held: false }) if ok_after_review => {
                    session.handle_input(FrictionInput::PressOk);
                }
                _ => {}
            }
            if session.is_terminal() {
                break;
            }
            let detent = match self.encoder.poll() {
                Some(delta @ (1 | -1)) => {
                    session.handle_input(FrictionInput::RotaryDelta(delta as i8));
                    true
                }
                Some(word) => {
                    log::warn!("signet-vault: unexpected encoder FIFO0 word {word:#010x}");
                    false
                }
                None => false,
            };
            if (ok.is_some() || detent) && !self.show_prompt(session, pages) {
                session.handle_input(FrictionInput::PressDeny);
                break;
            }
            // Sleep failures terminate the prompt without granting the action.
            if let Err(err) = tt.sleep_ms(5) {
                log::error!("signet-vault: input poll delay failed: {err:?}");
                session.handle_input(FrictionInput::PressDeny);
            }
        }
    }
}

#[cfg(not(feature = "hw-controls"))]
pub fn review_pages(_req: &ChallengeRequest) -> Vec<String> {
    Vec::new()
}

#[cfg(feature = "hw-controls")]
pub fn review_pages(req: &ChallengeRequest) -> Vec<String> {
    use signet_proto::ActionKind;
    use std::fmt::Write;

    let mut pages = Vec::new();
    if let (ActionKind::X402Payment, Some(intent)) = (req.kind, &req.eip3009) {
        let amount = intent.value_micro_usdc;
        pages.extend([
            format!(
                "USDC ${}.{:06} CHAIN {}",
                amount / 1_000_000,
                amount % 1_000_000,
                intent.chain_id
            ),
            format!(
                "VALID AFTER {} BEFORE {}",
                intent.valid_after, intent.valid_before
            ),
        ]);
        for (label, address) in [
            ("TO", intent.to),
            ("CONTRACT", intent.verifying_contract),
            ("FROM", intent.from),
        ] {
            let mut line = format!("{label} 0x");
            for byte in address {
                write!(line, "{byte:02x}").unwrap();
            }
            pages.push(line);
        }
        push_review_pages(
            &mut pages,
            &format!("TOKEN {} v{}", intent.token_name, intent.token_version),
        );
    }
    for line in &req.summary_lines {
        push_review_pages(&mut pages, line);
    }
    pages
}

#[cfg(feature = "hw-controls")]
fn push_review_pages(pages: &mut Vec<String>, line: &str) {
    use signet_oled::REVIEW_PAGE_BYTES;

    let mut page = String::new();
    for ch in line.chars() {
        let mut encoded = [0; 4];
        let escaped;
        let part: &str = if ch == ' ' || (ch.is_ascii_graphic() && ch != '\\') {
            ch.encode_utf8(&mut encoded)
        } else {
            escaped = ch.escape_default().to_string();
            &escaped
        };
        if page.len() + part.len() > REVIEW_PAGE_BYTES {
            pages.push(std::mem::take(&mut page));
        }
        page.push_str(part);
    }
    pages.push(page);
}
