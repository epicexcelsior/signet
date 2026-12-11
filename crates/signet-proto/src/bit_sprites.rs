//! Canonical Living Pixel Spark (Bit) art. Bit 31 is the leftmost pixel.

pub type Sprite32 = [u32; 32];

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

const fn body(s: &mut Sprite32, cx: i32, cy: i32, r: i32, glance: i32, blink: bool) {
    // Stepped diamond silhouette with a small lower-right cube facet.
    let mut y = -r;
    while y <= r {
        let ay = if y < 0 { -y } else { y };
        let w = r - ay + 2;
        dot(s, cx - w, cy + y);
        dot(s, cx + w, cy + y);
        if ay == r {
            line(s, cx - 2, cy + y, 1, 0, 5);
        }
        y += 1;
    }
    line(s, cx + r - 1, cy + 2, -1, 1, r - 1);
    let eye_y = cy - 1;
    if blink {
        line(s, cx - 4 + glance, eye_y, 1, 0, 2);
        line(s, cx + 2 + glance, eye_y, 1, 0, 2);
    } else {
        line(s, cx - 3 + glance, eye_y, 0, 1, 2);
        line(s, cx + 3 + glance, eye_y, 0, 1, 2);
    }
}

const fn sparkle(s: &mut Sprite32, x: i32, y: i32) {
    line(s, x - 1, y, 1, 0, 3);
    line(s, x, y - 1, 0, 1, 3);
}

const fn idle(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    let bob = [0, -1, -2, -1][frame];
    body(&mut s, 15, 16 + bob, 9, 0, frame == 3);
    line(&mut s, 11, 29, 1, 0, 9);
    line(&mut s, 13, 30, 1, 0, 5);
    s
}

const fn review(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(
        &mut s,
        11 + (frame % 2) as i32,
        17 - (frame / 2) as i32,
        8,
        [0, 1, 2, 1][frame],
        false,
    );
    line(&mut s, 25, 10, 1, 0, 5);
    line(&mut s, 24, 11, 0, 1, 13);
    line(&mut s, 30, 11, 0, 1, 13);
    line(&mut s, 25, 24, 1, 0, 5);
    line(&mut s, 26, 14, 1, 0, 3);
    line(&mut s, 26, 17, 1, 0, 3);
    dot(&mut s, 26 + (frame % 3) as i32, 20);
    line(&mut s, 7, 29, 1, 0, 9);
    s
}

const fn escalation(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(&mut s, 13 + (frame * 2) as i32, 19, 8, 0, false);
    if frame == 0 {
        line(&mut s, 25, 2, 1, 0, 5);
        line(&mut s, 24, 3, 0, 1, 9);
        line(&mut s, 30, 3, 0, 1, 9);
        line(&mut s, 25, 12, 1, 0, 5);
        line(&mut s, 27, 4, 0, 1, 4);
        dot(&mut s, 27, 10);
    } else {
        line(&mut s, 1, 15, 0, 1, 4);
        line(&mut s, 29, 20, 0, 1, 4);
    }
    s
}

const fn approved(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    // Elliptical portal, behind the leaping spark.
    let mut y = -10i32;
    while y <= 10 {
        let ay = if y < 0 { -y } else { y };
        let w = if ay > 8 {
            2
        } else if ay > 5 {
            5
        } else {
            6
        };
        dot(&mut s, 22 - w, 18 + y);
        dot(&mut s, 22 + w, 18 + y);
        y += 1;
    }
    body(
        &mut s,
        [10, 13, 17, 20][frame],
        [19, 14, 11, 16][frame],
        7,
        0,
        false,
    );
    sparkle(&mut s, 4, 5 + frame as i32);
    sparkle(&mut s, 29, 4);
    dot(&mut s, 6, 27);
    dot(&mut s, 30, 29 - frame as i32);
    s
}

const fn denied(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    body(
        &mut s,
        [13, 10, 9][frame],
        [18, 14, 18][frame],
        7,
        -1,
        false,
    );
    line(&mut s, 22, 12, 1, 0, 8);
    line(&mut s, 21, 13, 0, 1, 9);
    line(&mut s, 30, 13, 0, 1, 9);
    line(&mut s, 22, 22, 1, 1, 4);
    line(&mut s, 29, 22, -1, 1, 4);
    line(&mut s, 23, 15, 1, 1, 5);
    line(&mut s, 27, 15, -1, 1, 5);
    line(&mut s, 5, 29, 1, 0, 8);
    s
}

const fn stopped(frame: usize) -> Sprite32 {
    let mut s = [0; 32];
    line(&mut s, 3, 11, 1, 0, 26);
    line(&mut s, 3, 30, 1, 0, 26);
    line(&mut s, 3, 12, 0, 1, 18);
    line(&mut s, 28, 12, 0, 1, 18);
    body(&mut s, 15, 21, 6, 0, false);
    if frame == 0 {
        line(&mut s, 19, 5, 1, 0, 10);
        line(&mut s, 19, 10, 1, 0, 10);
        line(&mut s, 19, 5, 0, 1, 5);
        line(&mut s, 28, 5, 0, 1, 5);
        line(&mut s, 21, 1, 1, 0, 6);
        line(&mut s, 21, 2, 0, 1, 3);
        line(&mut s, 26, 2, 0, 1, 3);
        line(&mut s, 23, 7, 0, 1, 2);
    }
    s
}

pub const IDLE_FRAMES: [Sprite32; 4] = [idle(0), idle(1), idle(2), idle(3)];
pub const REVIEW_FRAMES: [Sprite32; 4] = [review(0), review(1), review(2), review(3)];
pub const T3_ESCALATION_FRAMES: [Sprite32; 2] = [escalation(0), escalation(1)];
pub const APPROVED_FRAMES: [Sprite32; 4] = [approved(0), approved(1), approved(2), approved(3)];
pub const DENIED_FRAMES: [Sprite32; 3] = [denied(0), denied(1), denied(2)];
pub const STOPPED_FRAMES: [Sprite32; 2] = [stopped(0), stopped(1)];
