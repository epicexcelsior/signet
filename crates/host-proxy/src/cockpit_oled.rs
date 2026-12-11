use std::time::Instant;

use signet_proto::{
    bit_sprites::{AnimationClock, BitAnimState, RESULT_HOLD_MS},
    oled_scene::{self, Framebuffer, Scene, DEMO_CAP_MICRO_USDC, FB_LEN},
    Decision, FrictionSession, RiskTier,
};

/// Paint simulated device state with the same renderer as the SSD1309.
pub(super) struct SimOled {
    since: Instant,
    clock: AnimationClock,
    result: Option<(BitAnimState, RiskTier, u64)>,
    pixels: Framebuffer,
    encoded: String,
}

impl SimOled {
    pub(super) fn new() -> Self {
        let mut oled = Self {
            since: Instant::now(),
            clock: AnimationClock::new(BitAnimState::Idle, 0),
            result: None,
            pixels: [0; FB_LEN],
            encoded: String::new(),
        };
        oled.update(true, 0, None, true);
        oled
    }

    pub(super) fn frame(&self) -> &str {
        &self.encoded
    }

    pub(super) fn record_decision(&mut self, decision: Decision, tier: RiskTier) {
        let state = match decision {
            Decision::Allow => BitAnimState::Approved,
            Decision::Deny | Decision::Timeout => BitAnimState::Denied,
            Decision::KillSwitch => BitAnimState::Stopped,
        };
        let now = self.elapsed_ms();
        self.clock.reset(state, now);
        self.result = Some((state, tier, now.saturating_add(RESULT_HOLD_MS)));
    }

    pub(super) fn clear_result(&mut self) {
        self.result = None;
    }

    pub(super) fn update(
        &mut self,
        armed: bool,
        spent: u64,
        review: Option<(&FrictionSession, &[String])>,
        force: bool,
    ) -> bool {
        let now = self.elapsed_ms();
        let mut scene = match review {
            Some((session, pages)) => Scene::review(session, pages, 0, spent, DEMO_CAP_MICRO_USDC),
            None => {
                let (state, tier) = self
                    .result
                    .filter(|&(_, _, end)| now < end)
                    .map_or((BitAnimState::Idle, ""), |(state, tier, _)| {
                        (state, tier.as_str())
                    });
                Scene {
                    state,
                    tier,
                    spent_micro_usdc: spent,
                    ..Scene::default()
                }
            }
        };
        scene.armed = armed;
        let state = if armed {
            scene.state
        } else {
            BitAnimState::Stopped
        };
        if !self.clock.advance(state, now) && !force {
            return false;
        }
        scene.anim_frame = self.clock.frame();
        let mut pixels = [0; FB_LEN];
        oled_scene::render(&mut pixels, &scene);
        if self.pixels == pixels {
            return false;
        }
        self.pixels = pixels;
        self.encoded = hex::encode(pixels);
        true
    }

    fn elapsed_ms(&self) -> u64 {
        self.since.elapsed().as_millis() as u64
    }
}
