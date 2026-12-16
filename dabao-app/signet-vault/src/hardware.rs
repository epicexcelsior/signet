#[cfg(feature = "hw-controls")]
#[path = "../../buttons-piezo-smoke/src/controls.rs"]
mod buttons;
#[cfg(feature = "hw-controls")]
#[path = "../../encoder-switch-smoke/src/controls.rs"]
mod encoder;

use signet_ipc::{
    pack_ui_tick, PackedUiTick, UiTelemetry, SERVER_NAME_SIGNET_UI_TELEMETRY,
    TELEMETRY_OPCODE_UI_TICK,
};
use signet_proto::{
    bit_sprites::{AnimationClock, BitAnimState, RESULT_HOLD_MS},
    oled_scene::Scene,
    Decision, FrictionInput, FrictionSession, RiskTier, OWC_QUANTUM_MICRO_USDC,
};
use std::sync::{Arc, Mutex};
use ticktimer::Ticktimer;
use xous_ipc::Buffer;

pub use signet_proto::oled_scene::review_pages;

/// A single latest observation, never a queue of obsolete animation frames.
/// Neither publisher nor worker holds this lock while doing IPC or USB I/O.
#[derive(Default)]
struct LatestTelemetry(Mutex<Option<UiTelemetry>>);

impl LatestTelemetry {
    fn publish(&self, frame: UiTelemetry) {
        if let Ok(mut slot) = self.0.try_lock() {
            *slot = Some(frame);
        }
    }

    fn take(&self) -> Option<UiTelemetry> {
        self.0.lock().ok()?.take()
    }
}

pub struct UiState {
    telemetry: Arc<LatestTelemetry>,
    animation: AnimationClock,
    dial_position: i32,
    last_armed: Option<bool>,
    spent: u64,
    cap: u64,
    result: Option<(Decision, RiskTier, u64)>,
}

impl Default for UiState {
    fn default() -> Self {
        Self {
            telemetry: Arc::new(LatestTelemetry::default()),
            animation: AnimationClock::new(BitAnimState::Idle, 0),
            dial_position: 0,
            last_armed: None,
            spent: 0,
            cap: 0,
            result: None,
        }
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
            oled.render_boot(_tt)?;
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
        // All connection lookup, archive allocation and synchronous memory loans
        // run off-thread. Slow/disconnected USB cannot delay physical STOP/DENY.
        let telemetry_slot = Arc::clone(&ui.telemetry);
        std::thread::spawn(move || {
            let Ok(tt) = Ticktimer::new() else {
                return;
            };
            let Ok(xns) = xous_names::XousNames::new() else {
                return;
            };
            let mut cid = None;
            loop {
                if cid.is_none() {
                    cid = xns.request_connection(SERVER_NAME_SIGNET_UI_TELEMETRY).ok();
                }
                if let (Some(connection), Some(frame)) = (cid, telemetry_slot.take()) {
                    if let Ok(buf) = Buffer::into_buf(frame) {
                        if buf
                            .lend(connection, TELEMETRY_OPCODE_UI_TICK as u32)
                            .is_err()
                        {
                            cid = None;
                        }
                    }
                }
                if tt.sleep_ms(if cid.is_some() { 5 } else { 500 }).is_err() {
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

    fn emit(&self, scene: &Scene<'_>, delta: i8, framebuffer: Option<[u8; 1024]>) {
        let words = pack_ui_tick(PackedUiTick {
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
        self.ui.telemetry.publish(UiTelemetry {
            words: words.map(|word| word as u32),
            dial_position: self.ui.dial_position,
            framebuffer: framebuffer.unwrap_or([0; 1024]),
            has_frame: framebuffer.is_some(),
            has_buttons: cfg!(feature = "hw-controls"),
            #[cfg(feature = "hw-controls")]
            ok_pressed: self.buttons.ok_pressed(),
            #[cfg(not(feature = "hw-controls"))]
            ok_pressed: false,
            #[cfg(feature = "hw-controls")]
            deny_pressed: self.buttons.deny_pressed(),
            #[cfg(not(feature = "hw-controls"))]
            deny_pressed: false,
        });
    }

    fn present(&mut self, scene: &Scene<'_>, delta: i8, _now: u64) -> bool {
        self.ui.dial_position = self.ui.dial_position.wrapping_add(i32::from(delta));
        #[cfg(not(feature = "hw-oled"))]
        let framebuffer = None;
        #[cfg(feature = "hw-oled")]
        let framebuffer = match &mut self.display {
            Some(display) => match display.render_scene(scene) {
                Ok(()) => Some(*display.framebuffer()),
                Err(err) => {
                    log::error!("signet-vault: OLED transfer failed: {err:?}");
                    self.display = None;
                    None
                }
            },
            None => None,
        };
        // Publish only bytes that the display transfer actually accepted.
        self.emit(scene, delta, framebuffer);
        !cfg!(feature = "hw-oled") || framebuffer.is_some()
    }

    pub fn idle_tick(&mut self, tt: &Ticktimer) {
        let now = tt.elapsed_ms();
        let armed = self.read_hardware_stop_switch_armed();
        let toggled = self.ui.last_armed != Some(armed);
        self.ui.last_armed = Some(armed);
        if toggled {
            self.ui.result = None;
        }
        let result_expired = self.ui.result.is_some_and(|(_, _, until)| now >= until);
        if result_expired {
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
        let (state, tier) = self
            .ui
            .result
            .map_or((BitAnimState::Idle, ""), |(decision, tier, _)| {
                (result_state(decision), tier.as_str())
            });
        let state = if armed { state } else { BitAnimState::Stopped };
        let timed = self.ui.animation.advance(state, now);
        if !(timed || toggled || result_expired || button || delta != 0) {
            return;
        }
        let scene = Scene {
            state,
            armed,
            anim_frame: self.ui.animation.frame(),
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
        self.ui.animation.reset(result_state(decision), now);
        self.ui.result = Some((decision, tier, now.saturating_add(RESULT_HOLD_MS)));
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
        self.present(
            &Scene::review(
                session,
                pages,
                self.ui.animation.frame(),
                self.ui.spent,
                self.ui.cap,
            ),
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
        let state = if session.tier() == RiskTier::T3 {
            BitAnimState::T3Escalation
        } else {
            BitAnimState::Review
        };
        self.ui.animation.reset(state, tt.elapsed_ms());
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
                    } else {
                        log::warn!("signet-vault: unexpected encoder word {word:#010x}");
                    }
                }
            }
            let timed = self.ui.animation.advance(state, now);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn observation(byte: u8) -> UiTelemetry {
        UiTelemetry {
            words: [0; 4],
            dial_position: 0,
            framebuffer: [byte; 1024],
            has_frame: true,
            has_buttons: true,
            ok_pressed: false,
            deny_pressed: false,
        }
    }

    #[test]
    fn telemetry_keeps_only_the_latest_committed_frame() {
        let slot = LatestTelemetry::default();
        slot.publish(observation(1));
        slot.publish(observation(2));
        assert_eq!(slot.take(), Some(observation(2)));
        assert_eq!(slot.take(), None);
    }

    #[test]
    fn publishing_never_waits_for_a_busy_worker() {
        let slot = LatestTelemetry::default();
        let guard = slot.0.lock().unwrap();
        slot.publish(observation(1));
        drop(guard);
        assert_eq!(slot.take(), None);
        slot.publish(observation(2));
        assert_eq!(slot.take(), Some(observation(2)));
    }
}
