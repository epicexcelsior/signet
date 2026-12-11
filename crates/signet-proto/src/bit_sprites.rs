//! Canonical Living Pixel Spark (Bit) art. Bit 31 is the leftmost pixel.

pub type Sprite32 = [u32; 32];

pub const IDLE_FLOAT_MS: u64 = 600;
pub const IDLE_BLINK_PERIOD_MS: u64 = 4_000;
pub const IDLE_BLINK_MS: u64 = 100;
pub const REACTION_FRAME_MS: u64 = 100;
const REVIEW_FRAME_MS: u64 = 180;
const STOPPED_FRAME_MS: u64 = 600;
pub const RESULT_HOLD_MS: u64 = 2_000;

/// Shared monotonic animation timing. Input and state changes remain immediate;
/// only idle motion uses the slower float cadence. Missed frames are not queued.
#[derive(Debug, Clone, Copy)]
pub struct AnimationClock {
    state: BitAnimState,
    started_ms: u64,
    frame: u8,
}

impl AnimationClock {
    pub const fn new(state: BitAnimState, now_ms: u64) -> Self {
        Self {
            state,
            started_ms: now_ms,
            frame: 0,
        }
    }

    pub fn reset(&mut self, state: BitAnimState, now_ms: u64) {
        *self = Self::new(state, now_ms);
    }

    pub const fn frame(&self) -> u8 {
        self.frame
    }

    pub fn advance(&mut self, state: BitAnimState, now_ms: u64) -> bool {
        if self.state != state {
            self.reset(state, now_ms);
            return true;
        }
        let elapsed = now_ms.saturating_sub(self.started_ms);
        let frame = if state == BitAnimState::Idle {
            let bob = (elapsed / IDLE_FLOAT_MS) % 4;
            let blinking = elapsed % IDLE_BLINK_PERIOD_MS >= IDLE_BLINK_PERIOD_MS - IDLE_BLINK_MS;
            bob as u8 + if blinking { 4 } else { 0 }
        } else {
            let frames = state.frames().len() as u64;
            (match state {
                BitAnimState::Review | BitAnimState::T3Escalation => {
                    elapsed / REVIEW_FRAME_MS % frames
                }
                BitAnimState::Stopped => elapsed / STOPPED_FRAME_MS % frames,
                _ => (elapsed / REACTION_FRAME_MS).min(frames - 1),
            }) as u8
        };
        let changed = frame != self.frame;
        self.frame = frame;
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum BitAnimState {
    Idle = 0,
    Review = 1,
    T3Escalation = 2,
    Approved = 3,
    Denied = 4,
    Stopped = 5,
}

impl BitAnimState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Review => "review",
            Self::T3Escalation => "t3_escalation",
            Self::Approved => "approved",
            Self::Denied => "denied",
            Self::Stopped => "stopped",
        }
    }

    pub const fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::Idle),
            1 => Some(Self::Review),
            2 => Some(Self::T3Escalation),
            3 => Some(Self::Approved),
            4 => Some(Self::Denied),
            5 => Some(Self::Stopped),
            _ => None,
        }
    }

    pub const fn frames(self) -> &'static [Sprite32] {
        match self {
            Self::Idle => &IDLE_FRAMES,
            Self::Review => &REVIEW_FRAMES,
            Self::T3Escalation => &T3_ESCALATION_FRAMES,
            Self::Approved => &APPROVED_FRAMES,
            Self::Denied => &DENIED_FRAMES,
            Self::Stopped => &STOPPED_FRAMES,
        }
    }

    pub fn frame_at(self, anim_frame: u8) -> &'static Sprite32 {
        // Every state has a nonempty, fixed-size frame table.
        &self.frames()[usize::from(anim_frame) % self.frames().len()]
    }
}

const fn dot(s: &mut Sprite32, x: i32, y: i32) {
    if x >= 0 && x < 32 && y >= 0 && y < 32 {
        s[y as usize] |= 1 << (31 - x);
    }
}

const fn line(s: &mut Sprite32, x: i32, y: i32, dx: i32, dy: i32, count: i32) {
    let mut i = 0;
    while i < count {
        dot(s, x + dx * i, y + dy * i);
        i += 1;
    }
}

#[derive(Clone, Copy)]
enum Face {
    Ready,
    Blink,
    Reading,
    Focused,
    Pleased,
}

// Bit is the latch at the gate. The chamfered shell and inset face stay
// recognisable even when the approval stamp or lock appears beside it.
const fn body(s: &mut Sprite32, x: i32, y: i32, face: Face) {
    line(s, x + 5, y, 1, 0, 9);
    line(s, x + 4, y + 1, -1, 1, 4);
    line(s, x + 14, y + 1, 1, 1, 4);
    line(s, x + 1, y + 5, 0, 1, 9);
    line(s, x + 17, y + 5, 0, 1, 9);
    line(s, x + 2, y + 14, 1, 1, 3);
    line(s, x + 16, y + 14, -1, 1, 3);
    line(s, x + 5, y + 17, 1, 0, 9);
    line(s, x + 18, y + 6, 1, 1, 2);
    line(s, x + 19, y + 8, 0, 1, 8);
    line(s, x + 18, y + 16, -1, 1, 3);
    line(s, x + 6, y + 19, 1, 0, 10);
    line(s, x + 6, y + 4, 1, 0, 7);
    let gaze = if matches!(face, Face::Reading) { 2 } else { 0 };
    if matches!(face, Face::Blink | Face::Pleased) {
        line(s, x + 5, y + 9, 1, 0, 3);
        line(s, x + 11, y + 9, 1, 0, 3);
    } else {
        line(s, x + 6 + gaze, y + 8, 0, 1, 3);
        line(s, x + 12 + gaze, y + 8, 0, 1, 3);
    }
    if matches!(face, Face::Focused) {
        line(s, x + 5, y + 6, 1, 1, 2);
        line(s, x + 13, y + 6, -1, 1, 2);
    }
    if matches!(face, Face::Pleased) {
        dot(s, x + 8, y + 12);
        dot(s, x + 10, y + 12);
        dot(s, x + 9, y + 13);
    } else {
        line(s, x + 8 + gaze / 2, y + 13, 1, 0, 3);
    }
}

const fn dock(s: &mut Sprite32, x: i32) {
    line(s, x, 28, 1, 0, 3);
    line(s, x + 12, 28, 1, 0, 3);
    line(s, x + 2, 30, 1, 0, 11);
}

const fn idle(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    let y = [7, 6, 5, 6][frame % 4];
    body(
        &mut s,
        5,
        y,
        if frame >= 4 { Face::Blink } else { Face::Ready },
    );
    dock(&mut s, 7);
    s
}

const fn slip(s: &mut Sprite32, x: i32, y: i32) {
    line(s, x, y, 1, 0, 7);
    line(s, x, y + 1, 0, 1, 11);
    line(s, x + 6, y + 1, 0, 1, 11);
    line(s, x, y + 12, 1, 0, 7);
}

const fn review(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, [1, 2, 2, 1][frame], 8, Face::Reading);
    slip(&mut s, 24, 10);
    line(&mut s, 26, 13, 1, 0, 3);
    line(&mut s, 26, 16, 1, 0, 3);
    line(&mut s, 26, 19, 1, 0, 3);
    dot(&mut s, 22, [13, 16, 19, 16][frame]);
    dock(&mut s, 3);
    s
}

const fn escalation(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, 1, 8 + frame as i32, Face::Focused);
    slip(&mut s, 24, 5);
    line(&mut s, 27, 8, 0, 1, 4);
    dot(&mut s, 27, 14);
    dock(&mut s, 3);
    s
}

const fn approved(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, 1, [7, 4, 5, 8][frame], Face::Pleased);
    let y = [12, 9, 7, 10][frame];
    slip(&mut s, 24, y);
    line(&mut s, 25, y + 7, 1, 1, 2);
    line(&mut s, 27, y + 7, 1, -1, 3);
    dock(&mut s, 3);
    s
}

const fn denied(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, [2, 0, 1][frame], 8, Face::Focused);
    // The latch braces behind a closed gate.
    line(&mut s, 24, 10, 0, 1, 15);
    line(&mut s, 30, 10, 0, 1, 15);
    line(&mut s, 24, 10, 1, 0, 7);
    line(&mut s, 24, 24, 1, 0, 7);
    line(&mut s, 26, 16, 1, 1, 3);
    line(&mut s, 28, 16, -1, 1, 3);
    dock(&mut s, 3);
    s
}

const fn stopped(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, 0, 9, Face::Focused);
    line(&mut s, 22, 14, 1, 0, 9);
    line(&mut s, 22, 22, 1, 0, 9);
    line(&mut s, 22, 15, 0, 1, 7);
    line(&mut s, 30, 15, 0, 1, 7);
    line(&mut s, 24, 9, 1, 0, 5);
    line(&mut s, 24, 10, 0, 1, 4);
    line(&mut s, 28, 10, 0, 1, 4);
    line(&mut s, 26, 17, 0, 1, 2);
    if frame == 0 {
        dot(&mut s, 26, 26);
    }
    dock(&mut s, 3);
    s
}

pub const IDLE_FRAMES: [Sprite32; 8] = [
    idle(0),
    idle(1),
    idle(2),
    idle(3),
    idle(4),
    idle(5),
    idle(6),
    idle(7),
];
pub const REVIEW_FRAMES: [Sprite32; 4] = [review(0), review(1), review(2), review(3)];
pub const T3_ESCALATION_FRAMES: [Sprite32; 2] = [escalation(0), escalation(1)];
pub const APPROVED_FRAMES: [Sprite32; 4] = [approved(0), approved(1), approved(2), approved(3)];
pub const DENIED_FRAMES: [Sprite32; 3] = [denied(0), denied(1), denied(2)];
pub const STOPPED_FRAMES: [Sprite32; 2] = [stopped(0), stopped(1)];
