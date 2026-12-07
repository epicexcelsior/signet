const DEBOUNCE_MS: u64 = 20;
const OK_HOLD_MS: u64 = 800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonEvent {
    Press,
    Release { held: bool },
    Hold,
}

pub struct Button {
    raw_pressed: bool,
    raw_since_ms: u64,
    pressed: bool,
    pressed_at_ms: Option<u64>,
    held: bool,
}

impl Button {
    pub fn new(pressed: bool, now_ms: u64) -> Self {
        Self {
            raw_pressed: pressed,
            raw_since_ms: now_ms,
            pressed,
            pressed_at_ms: None,
            held: false,
        }
    }

    pub fn poll(&mut self, pressed: bool, now_ms: u64, detect_hold: bool) -> Option<ButtonEvent> {
        if pressed != self.raw_pressed {
            self.raw_pressed = pressed;
            self.raw_since_ms = now_ms;
        }
        if self.pressed != pressed && now_ms - self.raw_since_ms >= DEBOUNCE_MS {
            self.pressed = pressed;
            if pressed {
                self.pressed_at_ms = Some(now_ms);
                self.held = false;
                return Some(ButtonEvent::Press);
            }
            return self
                .pressed_at_ms
                .take()
                .map(|_| ButtonEvent::Release { held: self.held });
        }
        if detect_hold
            && self.pressed
            && pressed
            && !self.held
            && self
                .pressed_at_ms
                .is_some_and(|start| now_ms - start > OK_HOLD_MS)
        {
            self.held = true;
            return Some(ButtonEvent::Hold);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_bounce_and_emits_only_one_hold() {
        let mut button = Button::new(false, 0);
        assert_eq!(button.poll(true, 5, true), None);
        assert_eq!(button.poll(false, 10, true), None);
        assert_eq!(button.poll(true, 19, true), None);
        assert_eq!(button.poll(true, 38, true), None);
        assert_eq!(button.poll(true, 39, true), Some(ButtonEvent::Press));
        assert_eq!(button.poll(true, 839, true), None);
        assert_eq!(button.poll(true, 840, true), Some(ButtonEvent::Hold));
        assert_eq!(button.poll(true, 920, true), None);
        assert_eq!(button.poll(false, 930, true), None);
        assert_eq!(
            button.poll(false, 950, true),
            Some(ButtonEvent::Release { held: true })
        );
    }

    #[test]
    fn preheld_ok_cannot_approve_and_a_fresh_tap_can() {
        let mut button = Button::new(true, 0);
        assert_eq!(button.poll(true, 801, true), None);
        assert_eq!(button.poll(false, 802, true), None);
        assert_eq!(button.poll(false, 822, true), None);
        assert_eq!(button.poll(true, 850, true), None);
        assert_eq!(button.poll(true, 870, true), Some(ButtonEvent::Press));
        assert_eq!(button.poll(false, 900, true), None);
        assert_eq!(
            button.poll(false, 920, true),
            Some(ButtonEvent::Release { held: false })
        );
    }
}
