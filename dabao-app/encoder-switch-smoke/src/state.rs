//! Host-testable state for the isolated encoder/stop-switch readout.

pub struct SmokeState {
    pub armed: bool,
    pub pos: i64,
    pub last_delta: i32,
    pub scroll_idx: i32,
}

impl SmokeState {
    pub fn new(armed: bool) -> Self {
        Self {
            armed,
            pos: 0,
            last_delta: 0,
            scroll_idx: 7,
        }
    }

    pub fn set_armed(&mut self, armed: bool) -> bool {
        if self.armed == armed {
            return false;
        }
        self.armed = armed;
        self.last_delta = 0;
        true
    }

    pub fn detent(&mut self, delta: i32) -> bool {
        if !self.armed || !matches!(delta, 1 | -1) {
            return false;
        }
        self.pos = self.pos.saturating_add(i64::from(delta));
        self.last_delta = delta;
        self.scroll_idx = (self.scroll_idx + delta).rem_euclid(16);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locked_detents_do_not_move_or_request_a_frame() {
        let mut state = SmokeState::new(false);
        for delta in [1, -1, 1, 1] {
            assert!(!state.detent(delta));
        }
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (0, 0, 7));
        assert!(!state.set_armed(false));
        assert!(state.set_armed(true));
        assert!(state.detent(-1));
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (-1, -1, 6));
        assert!(state.set_armed(false));
        assert!(!state.detent(1));
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (-1, 0, 6));
        assert!(state.set_armed(true));
        assert_eq!(state.last_delta, 0);
    }

    #[test]
    fn armed_detents_move_both_directions_and_wrap_the_cursor() {
        let mut state = SmokeState::new(true);
        for _ in 0..9 {
            assert!(state.detent(1));
        }
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (9, 1, 0));
        assert!(state.detent(-1));
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (8, -1, 15));
        assert!(!state.set_armed(true));
        for delta in [0, 2, -2, i32::MIN, i32::MAX] {
            assert!(!state.detent(delta));
        }
        assert_eq!((state.pos, state.last_delta, state.scroll_idx), (8, -1, 15));
    }

    #[test]
    fn position_saturates_without_stopping_cursor_feedback() {
        let mut state = SmokeState::new(true);
        state.pos = i64::MAX;
        assert!(state.detent(1));
        assert_eq!((state.pos, state.scroll_idx), (i64::MAX, 8));
        state.pos = i64::MIN;
        assert!(state.detent(-1));
        assert_eq!((state.pos, state.scroll_idx), (i64::MIN, 7));
    }
}
