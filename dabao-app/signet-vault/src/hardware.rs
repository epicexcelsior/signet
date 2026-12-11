#[cfg(feature = "hw-controls")]
#[path = "../../buttons-piezo-smoke/src/controls.rs"]
mod buttons;
#[cfg(feature = "hw-controls")]
#[path = "../../encoder-switch-smoke/src/controls.rs"]
mod encoder;

use signet_ipc::{
    pack_ui_tick, PackedUiTick, SERVER_NAME_SIGNET_UI_TELEMETRY, TELEMETRY_OPCODE_UI_TICK,
};
use signet_proto::{
    bit_sprites::BitAnimState, oled_scene::Scene, ChallengeRequest, Decision, FrictionInput,
    FrictionSession, RiskTier, OWC_QUANTUM_MICRO_USDC,
};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use ticktimer::Ticktimer;

const UNCONNECTED_CID: usize = usize::MAX;

pub struct UiState {
    telemetry_cid: Arc<AtomicUsize>,
    next_frame_ms: u64,
    anim_frame: u8,
    last_armed: Option<bool>,
    spent: u64,
    cap: u64,
    result: Option<(Decision, RiskTier, u64)>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            telemetry_cid: Arc::new(AtomicUsize::new(UNCONNECTED_CID)),
            next_frame_ms: 0,
            anim_frame: 0,
            last_armed: None,
            spent: 0,
            cap: 0,
            result: None,
        }
    }
}

impl UiState {
    fn advance_animation(&mut self, now: u64) -> bool {
        if now < self.next_frame_ms {
            return false;
        }
        self.next_frame_ms = now.saturating_add(100);
        self.anim_frame = self.anim_frame.wrapping_add(1);
        true
    }
}

pub struct Hardware {
    pub ui: UiState,
    #[cfg(feature = "hw-controls")]
    stop: encoder::StopSwitch,
    #[cfg(feature = "hw-controls")]
    buttons: std::sync::Arc<buttons::Buttons>,
    #[cfg(feature = "hw-controls")]
    audio: std::sync::mpsc::SyncSender<bool>,
    #[cfg(feature = "hw-controls")]
    idle_buttons: buttons::ButtonStates,
    #[cfg(feature = "hw-controls")]
    encoder: encoder::Encoder,
    #[cfg(feature = "hw-oled")]
    display: Option<signet_oled::Ssd1309>,
}

impl Hardware {
    pub fn new(_tt: &Ticktimer) -> Self {
        #[cfg(feature = "hw-oled")]
        {
            signet_oled::wait_for_hal();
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
        #[cfg(feature = "hw-controls")]
        let buttons = std::sync::Arc::new(buttons::Buttons::new(_tt));
        #[cfg(feature = "hw-controls")]
        let audio = {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let buttons = std::sync::Arc::clone(&buttons);
            std::thread::spawn(move || {
                while let Ok(deny) = rx.recv() {
                    buttons.chirp(deny, true);
                }
            });
            tx
        };
        let ui = UiState::default();
        // Resolve/reconnect telemetry on a dedicated background thread so the
        // input/signing thread never calls synchronous XousNames::request_connection.
        let telemetry_slot = Arc::clone(&ui.telemetry_cid);
        std::thread::spawn(move || {
            let Ok(tt) = Ticktimer::new() else {
                return;
            };
            let Ok(xns) = xous_names::XousNames::new() else {
                return;
            };
            loop {
                if telemetry_slot.load(Ordering::Acquire) == UNCONNECTED_CID {
                    if let Ok(cid) = xns.request_connection(SERVER_NAME_SIGNET_UI_TELEMETRY) {
                        telemetry_slot.store(cid as usize, Ordering::Release);
                    }
                }
                if tt.sleep_ms(500).is_err() {
                    break;
                }
            }
        });
        Self {
            ui,
            #[cfg(feature = "hw-controls")]
            stop,
            #[cfg(feature = "hw-controls")]
            idle_buttons: buttons.start_tracking(_tt.elapsed_ms()),
            #[cfg(feature = "hw-controls")]
            buttons,
            #[cfg(feature = "hw-controls")]
            audio,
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

    pub fn set_budget(&mut self, spent: u64, cap: u64) {
        self.ui.spent = spent;
        self.ui.cap = cap;
    }

    // Pure scalar-only non-blocking emit; connection lookup runs off-thread.
    fn emit(&mut self, scene: &Scene<'_>, delta: i8, _now: u64) {
        let raw_cid = self.ui.telemetry_cid.load(Ordering::Acquire);
        if raw_cid == UNCONNECTED_CID {
            return;
        }
        let cid = raw_cid as xous::CID;
        let [a, b, c, d] = pack_ui_tick(PackedUiTick {
            state_code: (if scene.armed {
                scene.state
            } else {
                BitAnimState::Stopped
            }) as u8,
            scroll_idx: scene.scroll_idx,
            scroll_total: scene.scroll_total,
            armed: scene.armed,
            anim_frame: scene.anim_frame,
            dial_delta: delta,
            wheel_char: if scene.tier == "T3" {
                scene.wheel_char as u8
            } else {
                0
            },
            dialed_code: scene.dialed.map(|digit| digit.map_or(0, |ch| ch as u8)),
            tier_code: match scene.tier {
                "T0" => 0,
                "T1" => 1,
                "T2" => 2,
                "T3" => 3,
                _ => 255,
            },
            spent_owc_ticks: (scene.spent_micro_usdc / OWC_QUANTUM_MICRO_USDC)
                .min(u64::from(u32::MAX)) as u32,
        });
        if let Err(err) = xous::try_send_message(
            cid,
            xous::Message::new_scalar(TELEMETRY_OPCODE_UI_TICK, a, b, c, d),
        ) {
            if err != xous::Error::ServerQueueFull {
                self.ui
                    .telemetry_cid
                    .store(UNCONNECTED_CID, Ordering::Release);
            }
        }
    }

    fn present(&mut self, scene: &Scene<'_>, delta: i8, now: u64) -> bool {
        self.emit(scene, delta, now);
        #[cfg(feature = "hw-oled")]
        {
            let Some(display) = &mut self.display else {
                return false;
            };
            if let Err(err) = display.render_scene(scene) {
                log::error!("signet-vault: OLED transfer failed: {err:?}");
                self.display = None;
                return false;
            }
        }
        true
    }

    pub fn idle_tick(&mut self, tt: &Ticktimer) {
        let now = tt.elapsed_ms();
        let armed = self.read_hardware_stop_switch_armed();
        let toggled = self.ui.last_armed != Some(armed);
        self.ui.last_armed = Some(armed);
        if toggled {
            self.ui.result = None;
            self.ui.anim_frame = 0;
            self.ui.next_frame_ms = now.saturating_add(100);
        }
        if self.ui.result.is_some_and(|(_, _, until)| now >= until) {
            self.ui.result = None;
        }
        #[cfg(feature = "hw-controls")]
        let (delta, button) = {
            let (ok, deny) = self.buttons.poll(&mut self.idle_buttons, now);
            let delta = match self.encoder.poll() {
                Some(word @ (-1 | 1)) => word as i8,
                Some(word) => {
                    log::warn!("signet-vault: unexpected encoder word {word:#010x}");
                    0
                }
                None => 0,
            };
            (delta, ok.is_some() || deny.is_some())
        };
        #[cfg(not(feature = "hw-controls"))]
        let (delta, button) = (0, false);
        let timed = self.ui.advance_animation(now);
        if !(timed || toggled || button || delta != 0) {
            return;
        }
        if delta != 0 {
            self.ui.anim_frame = self.ui.anim_frame.wrapping_add(1);
        }
        let (state, tier) = self
            .ui
            .result
            .map_or((BitAnimState::Idle, ""), |(decision, tier, _)| {
                (result_state(decision), tier.as_str())
            });
        let scene = Scene {
            state,
            armed,
            anim_frame: self.ui.anim_frame,
            tier,
            spent_micro_usdc: self.ui.spent,
            cap_micro_usdc: self.ui.cap,
            ..Scene::default()
        };
        self.present(&scene, delta, now);
    }

    // Called only after dropping the receipt IPC loan. Result animation runs
    // in idle_tick; the separate short audio thread never delays input polling.
    pub fn finish(&mut self, decision: Decision, tier: RiskTier, tt: &Ticktimer) {
        let now = tt.elapsed_ms();
        let armed = self.read_hardware_stop_switch_armed();
        self.ui.last_armed = Some(armed);
        self.ui.anim_frame = 0;
        self.ui.next_frame_ms = now.saturating_add(100);
        self.ui.result = Some((decision, tier, now.saturating_add(1_000)));
        let scene = Scene {
            state: result_state(decision),
            tier: tier.as_str(),
            armed,
            spent_micro_usdc: self.ui.spent,
            cap_micro_usdc: self.ui.cap,
            ..Scene::default()
        };
        self.present(&scene, 0, now);
        #[cfg(feature = "hw-controls")]
        if matches!(decision, Decision::Allow | Decision::Deny) {
            // One audio writer; a burst of results cannot queue unbounded work.
            let _ = self.audio.try_send(decision == Decision::Deny);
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
    fn show_prompt(
        &mut self,
        session: &FrictionSession,
        pages: &[String],
        delta: i8,
        now: u64,
    ) -> bool {
        let state = if session.tier() == RiskTier::T3 {
            BitAnimState::T3Escalation
        } else {
            BitAnimState::Review
        };
        self.present(
            &Scene {
                state,
                armed: session.is_armed(),
                tier: session.tier().as_str(),
                anim_frame: self.ui.anim_frame,
                review_text: pages.get(session.scroll_pos()).map_or("", String::as_str),
                scroll_idx: if session.total_lines() == 0 {
                    0
                } else {
                    session
                        .scroll_pos()
                        .saturating_add(1)
                        .min(u16::MAX as usize) as u16
                },
                scroll_total: session.total_lines().min(u16::MAX as usize) as u16,
                scrolled: session.scrolled_to_end(),
                confirm_code: session.confirm_code(),
                dialed: session.dialed_code(),
                wheel_char: session.current_dial_char(),
                spent_micro_usdc: self.ui.spent,
                cap_micro_usdc: self.ui.cap,
            },
            delta,
            now,
        )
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
        self.ui.anim_frame = 0;
        self.ui.next_frame_ms = tt.elapsed_ms().saturating_add(100);
        // Idle input cannot count as review of a prompt that was not visible.
        // Bound the drain and fail closed if the FIFO never becomes empty.
        for remaining in (0..=32).rev() {
            if self.encoder.poll().is_none() {
                break;
            }
            if !self.read_hardware_stop_switch_armed() {
                session.handle_input(FrictionInput::SetArmed(false));
                return;
            }
            if tt.elapsed_ms() > deadline_ms {
                session.handle_input(FrictionInput::TickTimeout);
                return;
            }
            if remaining == 0 {
                session.handle_input(FrictionInput::PressDeny);
                return;
            }
        }
        if !self.show_prompt(session, pages, 0, tt.elapsed_ms()) {
            session.handle_input(FrictionInput::PressDeny);
            return;
        }
        // Consume at most one physical detent between STOP and deadline checks.
        let mut states = self.buttons.start_tracking(tt.elapsed_ms());
        let mut ok_after_review = false;
        while !session.is_terminal() {
            let now = tt.elapsed_ms();
            if !self.read_hardware_stop_switch_armed() {
                session.handle_input(FrictionInput::SetArmed(false));
                self.show_prompt(session, pages, 0, now);
                break;
            }
            if now > deadline_ms {
                session.handle_input(FrictionInput::TickTimeout);
                break;
            }
            if self.buttons.deny_pressed() {
                session.handle_input(FrictionInput::PressDeny);
                self.show_prompt(session, pages, 0, now);
                break;
            }
            let (ok, deny) = self.buttons.poll(&mut states, now);
            if deny == Some(ButtonEvent::Press) {
                session.handle_input(FrictionInput::PressDeny);
            }
            match ok {
                Some(ButtonEvent::Press) => {
                    ok_after_review = session.tier() == RiskTier::T1 || session.scrolled_to_end();
                }
                Some(ButtonEvent::Hold) if ok_after_review => {
                    session.handle_input(FrictionInput::HoldOk);
                }
                Some(ButtonEvent::Release { held: false }) if ok_after_review => {
                    session.handle_input(FrictionInput::PressOk);
                }
                _ => {}
            }
            let mut delta = 0;
            if !session.is_terminal() {
                if let Some(word) = self.encoder.poll() {
                    if matches!(word, -1 | 1) {
                        delta = word as i8;
                        session.handle_input(FrictionInput::RotaryDelta(delta));
                        self.ui.anim_frame = self.ui.anim_frame.wrapping_add(1);
                    } else {
                        log::warn!("signet-vault: unexpected encoder word {word:#010x}");
                    }
                }
            }
            let timed = self.ui.advance_animation(now);
            if (timed || ok.is_some() || deny.is_some() || delta != 0)
                && !self.show_prompt(session, pages, delta, now)
            {
                session.handle_input(FrictionInput::PressDeny);
            }
            if session.is_terminal() {
                break;
            }
            if let Err(err) = tt.sleep_ms(5) {
                log::error!("signet-vault: input poll delay failed: {err:?}");
                session.handle_input(FrictionInput::PressDeny);
            }
        }
        self.idle_buttons = self.buttons.start_tracking(tt.elapsed_ms());
    }
}

fn result_state(decision: Decision) -> BitAnimState {
    match decision {
        Decision::Allow => BitAnimState::Approved,
        Decision::KillSwitch => BitAnimState::Stopped,
        Decision::Deny | Decision::Timeout => BitAnimState::Denied,
    }
}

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

fn push_review_pages(pages: &mut Vec<String>, line: &str) {
    use signet_proto::oled_scene::REVIEW_PAGE_BYTES;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_uses_deadlines_without_catching_up_or_blocking() {
        let mut ui = UiState {
            next_frame_ms: 100,
            ..UiState::default()
        };
        assert!(!ui.advance_animation(99));
        assert_eq!(ui.anim_frame, 0);
        assert!(ui.advance_animation(100));
        assert_eq!(ui.anim_frame, 1);
        assert!(!ui.advance_animation(100));
        assert!(ui.advance_animation(900));
        assert_eq!(ui.anim_frame, 2);
        assert!(!ui.advance_animation(999));
        assert!(ui.advance_animation(1_000));
    }

    #[test]
    fn smaller_review_zone_preserves_every_escaped_byte() {
        let text = format!("{}é\n\\", "a".repeat(59));
        let mut pages = Vec::new();
        push_review_pages(&mut pages, &text);
        assert!(pages
            .iter()
            .all(|page| page.len() <= signet_proto::oled_scene::REVIEW_PAGE_BYTES));
        assert_eq!(
            pages.concat(),
            format!("{}\\u{{e9}}\\n\\\\", "a".repeat(59))
        );
        assert_eq!(pages.len(), 2);
    }
}
