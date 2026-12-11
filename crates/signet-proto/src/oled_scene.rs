//! Allocation-free 128x64 scene renderer in SSD1309 page order.
//! Hardware and host previews consume this exact 1,024-byte buffer.

use crate::bit_sprites::BitAnimState;
use core::fmt::{self, Write};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
pub const FB_LEN: usize = WIDTH * HEIGHT / 8;
pub const REVIEW_COLUMNS: usize = 15;
pub const REVIEW_ROWS: usize = 4;
pub const REVIEW_PAGE_BYTES: usize = REVIEW_COLUMNS * REVIEW_ROWS;
pub type Framebuffer = [u8; FB_LEN];

#[derive(Debug, Clone, Copy)]
pub struct Scene<'a> {
    pub state: BitAnimState,
    pub anim_frame: u8,
    pub armed: bool,
    pub tier: &'a str,
    pub review_text: &'a str,
    /// One-based page number, or zero when no review is active.
    pub scroll_idx: u16,
    pub scroll_total: u16,
    pub scrolled: bool,
    pub confirm_code: [u8; 2],
    pub dialed: [Option<char>; 2],
    pub wheel_char: char,
    pub spent_micro_usdc: u64,
    pub cap_micro_usdc: u64,
}

impl Default for Scene<'_> {
    fn default() -> Self {
        Self {
            state: BitAnimState::Idle,
            anim_frame: 0,
            armed: true,
            tier: "",
            review_text: "",
            scroll_idx: 0,
            scroll_total: 0,
            scrolled: false,
            confirm_code: *b"00",
            dialed: [None; 2],
            wheel_char: '0',
            spent_micro_usdc: 0,
            cap_micro_usdc: 5_000_000,
        }
    }
}

// Small formatting scratchpad; overflowing content is clipped, never allocated.
struct Label {
    bytes: [u8; 96],
    len: usize,
}

impl Label {
    fn new() -> Self {
        Self {
            bytes: [0; 96],
            len: 0,
        }
    }

    fn as_bytes(&self) -> &[u8] {
        self.bytes.get(..self.len).unwrap_or(&[])
    }
}

impl Write for Label {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for &byte in s.as_bytes() {
            let Some(dest) = self.bytes.get_mut(self.len) else {
                return Err(fmt::Error);
            };
            *dest = byte;
            self.len += 1;
        }
        Ok(())
    }
}

pub fn pixel(fb: &Framebuffer, x: usize, y: usize) -> bool {
    if x >= WIDTH || y >= HEIGHT {
        return false;
    }
    fb.get((y / 8) * WIDTH + x)
        .is_some_and(|b| b & (1 << (y % 8)) != 0)
}

fn set(fb: &mut Framebuffer, x: usize, y: usize) {
    if x < WIDTH && y < HEIGHT {
        if let Some(byte) = fb.get_mut((y / 8) * WIDTH + x) {
            *byte |= 1 << (y % 8);
        }
    }
}

fn text(fb: &mut Framebuffer, y: usize, bytes: &[u8], preserve_case: bool) {
    for (i, &ch) in bytes.iter().take(REVIEW_COLUMNS).enumerate() {
        let glyph = if preserve_case {
            review_glyph(ch)
        } else {
            glyph_5x7(ch)
        };
        for (x, bits) in glyph.into_iter().enumerate() {
            for row in 0..7 {
                if bits & (1 << row) != 0 {
                    set(fb, 38 + i * 6 + x, y + row);
                }
            }
        }
    }
}

pub fn render(fb: &mut Framebuffer, scene: &Scene<'_>) {
    fb.fill(0);
    for x in 0..WIDTH {
        set(fb, x, 0);
        set(fb, x, HEIGHT - 1);
    }
    for y in 0..HEIGHT {
        set(fb, 0, y);
        set(fb, WIDTH - 1, y);
    }
    let state = if scene.armed {
        scene.state
    } else {
        BitAnimState::Stopped
    };
    for (y, &row) in state.frame_at(scene.anim_frame).iter().enumerate() {
        for x in 0..32 {
            if row & (1 << (31 - x)) != 0 {
                set(fb, 2 + x, 15 + y);
            }
        }
    }
    match state {
        BitAnimState::Idle => {
            text(fb, 9, b"READY", false);
            text(fb, 23, b"CAGE LOCKED", false);
            let mut label = Label::new();
            let spent = scene.spent_micro_usdc / 10_000;
            let cap = scene.cap_micro_usdc / 10_000;
            let _ = write!(
                label,
                "OWC ${}.{:02}/${}.{:02}",
                spent / 100,
                spent % 100,
                cap / 100,
                cap % 100
            );
            // Very large totals occupy two lines instead of silently hiding digits.
            for (row, chunk) in label.as_bytes().chunks(REVIEW_COLUMNS).take(2).enumerate() {
                text(fb, 37 + row * 9, chunk, false);
            }
        }
        BitAnimState::Review | BitAnimState::T3Escalation => {
            if state == BitAnimState::T3Escalation {
                text(fb, 3, b"T3 ESCALATION", false);
            } else {
                text(fb, 3, scene.tier.as_bytes(), false);
            }
            for (row, chunk) in scene
                .review_text
                .as_bytes()
                .chunks(REVIEW_COLUMNS)
                .take(REVIEW_ROWS)
                .enumerate()
            {
                text(fb, 13 + row * 8, chunk, true);
            }
            let mut label = Label::new();
            let _ = write!(
                label,
                "SCROLL {}/{} >>>",
                scene.scroll_idx, scene.scroll_total
            );
            text(fb, 46, label.as_bytes(), false);
            let hint = if scene.tier == "T3" && scene.scrolled {
                let mut dial = Label::new();
                let _ = write!(
                    dial,
                    "{}{} [{}{}] ",
                    char::from(scene.confirm_code[0]),
                    char::from(scene.confirm_code[1]),
                    scene.dialed[0].unwrap_or('_'),
                    scene.dialed[1].unwrap_or('_')
                );
                if scene.dialed.iter().all(Option::is_some) {
                    let _ = write!(dial, "OK SEND");
                } else {
                    let _ = write!(dial, "TURN:{}", scene.wheel_char);
                }
                text(fb, 55, dial.as_bytes(), false);
                None
            } else if scene.tier == "T3" {
                Some("DIAL + DENY")
            } else if scene.tier == "T1" || scene.scrolled {
                Some("HOLD OK / DENY")
            } else {
                Some("TURN TO REVIEW")
            };
            if let Some(hint) = hint {
                text(fb, 55, hint.as_bytes(), false);
            }
            let progress = usize::from(scene.scroll_idx.min(scene.scroll_total)) * 88
                / usize::from(scene.scroll_total.max(1));
            for x in 38..126 {
                if x < 38 + progress {
                    set(fb, x, 62);
                }
            }
            // Moving cursor remains visible at either end of physical review.
            set(
                fb,
                38 + (progress.saturating_sub(1) + usize::from(scene.anim_frame % 4)).min(88),
                61,
            );
        }
        BitAnimState::Approved | BitAnimState::Denied => {
            text(
                fb,
                18,
                if state == BitAnimState::Approved {
                    b"SIGNED OK"
                } else {
                    b"BLOCKED"
                },
                false,
            );
            text(fb, 34, scene.tier.as_bytes(), false);
        }
        BitAnimState::Stopped => {
            text(fb, 18, b"STOPPED", false);
            text(fb, 34, b"FAIL CLOSED", false);
        }
    }
}

/// Compact 5x7 uppercase + digit + punctuation bitmap font (LSB = top row).
pub fn glyph_5x7(c: u8) -> [u8; 5] {
    match c.to_ascii_uppercase() {
        b'A' => [0x7E, 0x11, 0x11, 0x11, 0x7E],
        b'B' => [0x7F, 0x49, 0x49, 0x49, 0x36],
        b'C' => [0x3E, 0x41, 0x41, 0x41, 0x22],
        b'D' => [0x7F, 0x41, 0x41, 0x22, 0x1C],
        b'E' => [0x7F, 0x49, 0x49, 0x49, 0x41],
        b'F' => [0x7F, 0x09, 0x09, 0x09, 0x01],
        b'G' => [0x3E, 0x41, 0x49, 0x49, 0x7A],
        b'H' => [0x7F, 0x08, 0x08, 0x08, 0x7F],
        b'I' => [0x00, 0x41, 0x7F, 0x41, 0x00],
        b'J' => [0x20, 0x40, 0x41, 0x3F, 0x01],
        b'K' => [0x7F, 0x08, 0x14, 0x22, 0x41],
        b'L' => [0x7F, 0x40, 0x40, 0x40, 0x40],
        b'M' => [0x7F, 0x02, 0x0C, 0x02, 0x7F],
        b'N' => [0x7F, 0x04, 0x08, 0x10, 0x7F],
        b'O' => [0x3E, 0x41, 0x41, 0x41, 0x3E],
        b'P' => [0x7F, 0x09, 0x09, 0x09, 0x06],
        b'Q' => [0x3E, 0x41, 0x51, 0x21, 0x5E],
        b'R' => [0x7F, 0x09, 0x19, 0x29, 0x46],
        b'S' => [0x46, 0x49, 0x49, 0x49, 0x31],
        b'T' => [0x01, 0x01, 0x7F, 0x01, 0x01],
        b'U' => [0x3F, 0x40, 0x40, 0x40, 0x3F],
        b'V' => [0x1F, 0x20, 0x40, 0x20, 0x1F],
        b'W' => [0x3F, 0x40, 0x38, 0x40, 0x3F],
        b'X' => [0x63, 0x14, 0x08, 0x14, 0x63],
        b'Y' => [0x07, 0x08, 0x70, 0x08, 0x07],
        b'Z' => [0x61, 0x51, 0x49, 0x45, 0x43],
        b'0' => [0x3E, 0x51, 0x49, 0x45, 0x3E],
        b'1' => [0x00, 0x42, 0x7F, 0x40, 0x00],
        b'2' => [0x42, 0x61, 0x51, 0x49, 0x46],
        b'3' => [0x21, 0x41, 0x45, 0x4B, 0x31],
        b'4' => [0x18, 0x14, 0x12, 0x7F, 0x10],
        b'5' => [0x27, 0x45, 0x45, 0x45, 0x39],
        b'6' => [0x3C, 0x4A, 0x49, 0x49, 0x30],
        b'7' => [0x01, 0x71, 0x09, 0x05, 0x03],
        b'8' => [0x36, 0x49, 0x49, 0x49, 0x36],
        b'9' => [0x06, 0x49, 0x49, 0x29, 0x1E],
        b'.' => [0x00, 0x60, 0x60, 0x00, 0x00],
        b'-' => [0x08, 0x08, 0x08, 0x08, 0x08],
        b':' => [0x00, 0x36, 0x36, 0x00, 0x00],
        b'!' => [0x00, 0x00, 0x5F, 0x00, 0x00],
        b'"' => [0x00, 0x07, 0x00, 0x07, 0x00],
        b'#' => [0x14, 0x7F, 0x14, 0x7F, 0x14],
        b'$' => [0x24, 0x2A, 0x7F, 0x2A, 0x12],
        b'%' => [0x23, 0x13, 0x08, 0x64, 0x62],
        b'&' => [0x36, 0x49, 0x56, 0x20, 0x50],
        b'\'' => [0x00, 0x05, 0x03, 0x00, 0x00],
        b'(' => [0x00, 0x1C, 0x22, 0x41, 0x00],
        b')' => [0x00, 0x41, 0x22, 0x1C, 0x00],
        b'*' => [0x14, 0x08, 0x3E, 0x08, 0x14],
        b'+' => [0x08, 0x08, 0x3E, 0x08, 0x08],
        b',' => [0x00, 0x50, 0x30, 0x00, 0x00],
        b'/' => [0x20, 0x10, 0x08, 0x04, 0x02],
        b';' => [0x00, 0x56, 0x36, 0x00, 0x00],
        b'<' => [0x08, 0x14, 0x22, 0x41, 0x00],
        b'=' => [0x14, 0x14, 0x14, 0x14, 0x14],
        b'>' => [0x00, 0x41, 0x22, 0x14, 0x08],
        b'?' => [0x02, 0x01, 0x59, 0x09, 0x06],
        b'@' => [0x3E, 0x41, 0x5D, 0x55, 0x1E],
        b'[' => [0x00, 0x7F, 0x41, 0x41, 0x00],
        b'\\' => [0x02, 0x04, 0x08, 0x10, 0x20],
        b']' => [0x00, 0x41, 0x41, 0x7F, 0x00],
        b'^' => [0x04, 0x02, 0x01, 0x02, 0x04],
        b'_' => [0x40; 5],
        b'`' => [0x00, 0x01, 0x03, 0x04, 0x00],
        b'{' => [0x08, 0x36, 0x41, 0x41, 0x00],
        b'|' => [0x00, 0x00, 0x7F, 0x00, 0x00],
        b'}' => [0x00, 0x41, 0x41, 0x36, 0x08],
        b'~' => [0x08, 0x04, 0x08, 0x10, 0x08],
        b' ' => [0; 5],
        _ => [0x02, 0x01, 0x59, 0x09, 0x06],
    }
}

// Preserve case in reviewed commands and paths. Status labels use the original uppercase font.
pub fn review_glyph(c: u8) -> [u8; 5] {
    match c {
        b'a' => [0x20, 0x54, 0x54, 0x54, 0x78],
        b'b' => [0x7F, 0x48, 0x44, 0x44, 0x38],
        b'c' => [0x38, 0x44, 0x44, 0x44, 0x20],
        b'd' => [0x38, 0x44, 0x44, 0x48, 0x7F],
        b'e' => [0x38, 0x54, 0x54, 0x54, 0x18],
        b'f' => [0x08, 0x7E, 0x09, 0x01, 0x02],
        b'g' => [0x0C, 0x52, 0x52, 0x52, 0x3E],
        b'h' => [0x7F, 0x08, 0x04, 0x04, 0x78],
        b'i' => [0x00, 0x44, 0x7D, 0x40, 0x00],
        b'j' => [0x20, 0x40, 0x44, 0x3D, 0x00],
        b'k' => [0x7F, 0x10, 0x28, 0x44, 0x00],
        b'l' => [0x00, 0x41, 0x7F, 0x40, 0x00],
        b'm' => [0x7C, 0x04, 0x18, 0x04, 0x78],
        b'n' => [0x7C, 0x08, 0x04, 0x04, 0x78],
        b'o' => [0x38, 0x44, 0x44, 0x44, 0x38],
        b'p' => [0x7C, 0x14, 0x14, 0x14, 0x08],
        b'q' => [0x08, 0x14, 0x14, 0x18, 0x7C],
        b'r' => [0x7C, 0x08, 0x04, 0x04, 0x08],
        b's' => [0x48, 0x54, 0x54, 0x54, 0x20],
        b't' => [0x04, 0x3F, 0x44, 0x40, 0x20],
        b'u' => [0x3C, 0x40, 0x40, 0x20, 0x7C],
        b'v' => [0x1C, 0x20, 0x40, 0x20, 0x1C],
        b'w' => [0x3C, 0x40, 0x30, 0x40, 0x3C],
        b'x' => [0x44, 0x28, 0x10, 0x28, 0x44],
        b'y' => [0x0C, 0x50, 0x50, 0x50, 0x3C],
        b'z' => [0x44, 0x64, 0x54, 0x4C, 0x44],
        _ => glyph_5x7(c),
    }
}
