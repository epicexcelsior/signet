//! Allocation-free 128x64 scene renderer in SSD1309 page order.
//! Hardware and host previews consume this exact 1,024-byte buffer.

use crate::bit_sprites::BitAnimState;
use crate::{ActionKind, ChallengeRequest, FrictionSession, RiskTier};
use alloc::{format, string::String, vec::Vec};
use core::fmt::{self, Write};

pub const WIDTH: usize = 128;
pub const HEIGHT: usize = 64;
pub const FB_LEN: usize = WIDTH * HEIGHT / 8;
pub const DEMO_CAP_MICRO_USDC: u64 = 5_000_000;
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
            cap_micro_usdc: DEMO_CAP_MICRO_USDC,
        }
    }
}

impl<'a> Scene<'a> {
    /// Build the same review page, progress and code-dial scene in firmware and
    /// simulation. Callers must paginate before constructing the friction session.
    pub fn review(
        session: &FrictionSession,
        pages: &'a [String],
        anim_frame: u8,
        spent_micro_usdc: u64,
        cap_micro_usdc: u64,
    ) -> Self {
        Self {
            state: if session.tier() == RiskTier::T3 {
                BitAnimState::T3Escalation
            } else {
                BitAnimState::Review
            },
            armed: session.is_armed(),
            tier: session.tier().as_str(),
            anim_frame,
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
            spent_micro_usdc,
            cap_micro_usdc,
        }
    }
}

/// Preserve every reviewed byte, escaping control/non-ASCII characters so host
/// previews and the physical OLED review exactly the same complete intent.
pub fn review_pages(req: &ChallengeRequest) -> Vec<String> {
    let mut pages = Vec::new();
    if let (ActionKind::X402Payment, Some(intent)) = (req.kind, &req.eip3009) {
        let amount = intent.value_micro_usdc;
        for line in [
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
        ] {
            push_review_pages(&mut pages, &line);
        }
        for (label, address) in [
            ("TO", intent.to),
            ("CONTRACT", intent.verifying_contract),
            ("FROM", intent.from),
        ] {
            let mut line = format!("{label} 0x");
            for byte in address {
                // String formatting cannot overflow its allocation.
                let _ = write!(line, "{byte:02x}");
            }
            push_review_pages(&mut pages, &line);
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
    let mut page = String::new();
    for ch in line.chars() {
        let mut encoded = [0; 4];
        let escaped;
        let part: &str = if ch == ' ' || (ch.is_ascii_graphic() && ch != '\\') {
            ch.encode_utf8(&mut encoded)
        } else {
            escaped = format!("{}", ch.escape_default());
            &escaped
        };
        if page.len() + part.len() > REVIEW_PAGE_BYTES {
            pages.push(core::mem::take(&mut page));
        }
        page.push_str(part);
    }
    pages.push(page);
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

const TEXT_X: usize = 38;
const TEXT_END: usize = 127;

fn text_at(fb: &mut Framebuffer, start_x: usize, y: usize, bytes: &[u8], preserve_case: bool) {
    for (i, &ch) in bytes.iter().take(REVIEW_COLUMNS).enumerate() {
        let glyph = if preserve_case {
            review_glyph(ch)
        } else {
            glyph_5x7(ch)
        };
        for (x, bits) in glyph.into_iter().enumerate() {
            for row in 0..7 {
                if bits & (1 << row) != 0 {
                    set(fb, start_x + i * 6 + x, y + row);
                }
            }
        }
    }
}

fn text(fb: &mut Framebuffer, y: usize, bytes: &[u8]) {
    text_at(fb, TEXT_X, y, bytes, false);
}

fn line(fb: &mut Framebuffer, x: usize, end: usize, y: usize) {
    for x in x..end {
        set(fb, x, y);
    }
}

fn tier_badge(fb: &mut Framebuffer, y: usize, tier: &str) {
    if matches!(tier, "T0" | "T1" | "T2" | "T3") {
        let x = TEXT_END - 19;
        line(fb, x + 1, TEXT_END - 1, y);
        line(fb, x + 1, TEXT_END - 1, y + 8);
        for row in (y + 1)..(y + 8) {
            set(fb, x, row);
            set(fb, TEXT_END - 1, row);
        }
        text_at(fb, x + 4, y + 1, tier.as_bytes(), false);
    }
}

fn progress(fb: &mut Framebuffer, idx: u16, total: u16) {
    if total == 0 {
        return;
    }
    let idx = idx.min(total);
    let mut label = Label::new();
    let _ = write!(label, "{idx}/{total}");
    let digits = total.ilog10() as usize + 1;
    let rail_end = TEXT_END - (digits * 2 + 1) * 6 - 4;
    text_at(fb, TEXT_END - label.len * 6, 46, label.as_bytes(), false);

    let segments = if total <= 8 { usize::from(total) } else { 1 };
    let width = rail_end - TEXT_X;
    for segment in 0..segments {
        let left = TEXT_X + segment * width / segments;
        let right = TEXT_X + (segment + 1) * width / segments - 1;
        let fill = if segments == 1 {
            left + (right - left) * usize::from(idx) / usize::from(total)
        } else if segment < usize::from(idx) {
            right
        } else {
            left
        };
        line(fb, left, right, 47);
        line(fb, left, right, 51);
        for y in 48..51 {
            set(fb, left, y);
            set(fb, right - 1, y);
            line(fb, left, fill, y);
        }
    }
}

pub fn render(fb: &mut Framebuffer, scene: &Scene<'_>) {
    fb.fill(0);
    for y in [0, HEIGHT - 1] {
        line(fb, 2, WIDTH - 2, y);
    }
    for y in 2..HEIGHT - 2 {
        set(fb, 0, y);
        set(fb, WIDTH - 1, y);
    }
    for (x, y) in [
        (1, 1),
        (WIDTH - 2, 1),
        (1, HEIGHT - 2),
        (WIDTH - 2, HEIGHT - 2),
    ] {
        set(fb, x, y);
    }
    let state = if scene.armed {
        scene.state
    } else {
        BitAnimState::Stopped
    };
    let frame = if matches!(state, BitAnimState::Review | BitAnimState::T3Escalation) {
        // Turning the knob shifts Bit's gaze immediately, apart from the slow scan loop.
        scene
            .anim_frame
            .wrapping_add(scene.scroll_idx.saturating_sub(1) as u8)
    } else {
        scene.anim_frame
    };
    for (y, &row) in state.frame_at(frame).iter().enumerate() {
        for x in 0..32 {
            if row & (1 << (31 - x)) != 0 {
                set(fb, 2 + x, 15 + y);
            }
        }
    }
    match state {
        BitAnimState::Idle => {
            text(fb, 17, b"READY");
            line(fb, TEXT_X, TEXT_END - 2, 28);
            text(fb, 33, b"SPEND");
            let mut label = Label::new();
            let spent = scene.spent_micro_usdc / 10_000;
            let cap = scene.cap_micro_usdc / 10_000;
            let _ = write!(
                label,
                "${}.{:02} / ${}.{:02}",
                spent / 100,
                spent % 100,
                cap / 100,
                cap % 100
            );
            for (row, chunk) in label.as_bytes().chunks(REVIEW_COLUMNS).take(2).enumerate() {
                text(fb, 43 + row * 9, chunk);
            }
        }
        BitAnimState::Review | BitAnimState::T3Escalation => {
            let title: &[u8] = if scene.tier == "SIGNET" {
                b"SIGNET"
            } else {
                b"REVIEW"
            };
            text(fb, 3, title);
            tier_badge(fb, 2, scene.tier);
            line(fb, TEXT_X, TEXT_END - 2, 12);
            for (row, chunk) in scene
                .review_text
                .as_bytes()
                .chunks(REVIEW_COLUMNS)
                .take(REVIEW_ROWS)
                .enumerate()
            {
                text_at(fb, TEXT_X, 14 + row * 8, chunk, true);
            }
            progress(fb, scene.scroll_idx, scene.scroll_total);
            if scene.tier == "T3" && scene.scrolled {
                let mut dial = Label::new();
                let _ = write!(
                    dial,
                    "{}{} [{}{}]",
                    char::from(scene.confirm_code[0]),
                    char::from(scene.confirm_code[1]),
                    scene.dialed[0].unwrap_or('_'),
                    scene.dialed[1].unwrap_or('_')
                );
                if scene.dialed.iter().all(Option::is_some) {
                    let _ = write!(dial, " TAP OK");
                } else {
                    let _ = write!(dial, " TURN {}", scene.wheel_char);
                }
                text(fb, 55, dial.as_bytes());
            } else if scene.tier == "T1" {
                text(fb, 55, b"TAP OK / DENY");
            } else if scene.tier == "T2" && scene.scrolled {
                text(fb, 55, b"HOLD OK / DENY");
            } else if scene.scroll_total > 0 {
                text(fb, 55, b"TURN TO REVIEW");
            }
        }
        BitAnimState::Approved | BitAnimState::Denied => {
            text(
                fb,
                20,
                if state == BitAnimState::Approved {
                    b"APPROVED"
                } else {
                    b"BLOCKED"
                },
            );
            line(fb, TEXT_X, TEXT_END - 2, 31);
            tier_badge(fb, 36, scene.tier);
        }
        BitAnimState::Stopped => {
            text(fb, 20, b"STOPPED");
            line(fb, TEXT_X, TEXT_END - 2, 31);
            text(fb, 38, b"RE-ARM SWITCH");
        }
    }
}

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
