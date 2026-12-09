//! SSD1309 framebuffer and SPI2 transport for the Dabao wiring in docs/HARDWARE_PINOUT.md.

use bao1x_api::iox::IoxHal;
use bao1x_api::{
    IoSetup, IoxDir, IoxDriveStrength, IoxEnable, IoxFunction, IoxPort, IoxValue, PeriphId,
    SpimChannel, UdmaGlobalConfig,
};
use bao1x_hal::udma::{Spim, SpimClkPha, SpimClkPol, SpimCs, SpimEndian};
use bao1x_hal_service::{ClockManager, UdmaGlobal};

pub const OLED_W: usize = 128;

/// Block until PID 7 (`bao1x-hal-service`) registers `SERVER_NAME_BAO1X_HAL`.
///
/// Upstream `Hal::new()`, `IoxHal::new()`, `UdmaGlobal::new()`, and `ClockManager::new()`
/// call non-blocking `XousNames::request_connection`, which panics with `ServerNotFound`
/// if a detached Dabao app starts before `bao1x-hal-service` finishes registering.
pub fn wait_for_hal() {
    let xns = xous_names::XousNames::new().unwrap();
    let _ = xns
        .request_connection_blocking(bao1x_api::SERVER_NAME_BAO1X_HAL)
        .expect("signet-oled: bao1x-hal-service unavailable");
}
const OLED_H: usize = 64;
const REVIEW_COLUMNS: usize = 20;
const REVIEW_ROWS: usize = 4;
pub const REVIEW_PAGE_BYTES: usize = REVIEW_COLUMNS * REVIEW_ROWS;
const OLED_PAGES: usize = OLED_H / 8;
const FB_LEN: usize = OLED_W * OLED_PAGES; // 1024 bytes

const SPI_PORT: IoxPort = IoxPort::PC;
const PIN_SCLK: u8 = 0; // PC0
const PIN_MOSI: u8 = 1; // PC1
const PIN_DC: u8 = 2; // PC2 (A0)
const PIN_CS: u8 = 3; // PC3
const PIN_RST: u8 = 12; // PC12

pub struct Ssd1309 {
    spim: Spim,
    faulted: bool,
    iox: IoxHal,
    fb: [u8; FB_LEN],
}

impl Ssd1309 {
    pub fn init(tt: &ticktimer::Ticktimer) -> Result<Self, xous::Error> {
        wait_for_hal();
        let iox = IoxHal::new();

        // SPI2 CLK (PC0), MOSI (PC1), CS0 (PC3) -> AF2 (matches baosec::setup_display_pins)
        for &pin in &[PIN_SCLK, PIN_MOSI] {
            iox.setup_pin(
                SPI_PORT,
                pin,
                Some(IoxDir::Output),
                Some(IoxFunction::AF2),
                None,
                None,
                Some(IoxEnable::Enable),
                Some(IoxDriveStrength::Drive2mA),
            );
        }
        iox.setup_pin(
            SPI_PORT,
            PIN_CS,
            Some(IoxDir::Output),
            Some(IoxFunction::AF2),
            None,
            Some(IoxEnable::Enable),
            Some(IoxEnable::Enable),
            Some(IoxDriveStrength::Drive2mA),
        );

        // DC (PC2 / A0) and RST (PC12) -> direct-drive GPIO outputs
        for &pin in &[PIN_DC, PIN_RST] {
            iox.setup_pin(
                SPI_PORT,
                pin,
                Some(IoxDir::Output),
                Some(IoxFunction::Gpio),
                None,
                None,
                Some(IoxEnable::Enable),
                Some(IoxDriveStrength::Drive2mA),
            );
        }

        // Enable UDMA clock for SPI2
        let udma_global = UdmaGlobal::new();
        udma_global.clock(PeriphId::from(SpimChannel::Channel2), true);

        let clk_mgr = ClockManager::new();
        let perclk = clk_mgr.get_per();
        log::info!(
            "signet-oled: perclk={} Hz, configuring SPI2 @ 2 MHz",
            perclk
        );

        // Allocate equal TX and dummy-RX IFRAM buffers so `txrx_await` guarantees
        // every bit has shifted out on the wire before toggling DC (same pattern as sh1107.rs).
        let mut spim = unsafe {
            Spim::new(
                SpimChannel::Channel2,
                2_000_000,
                perclk / 2,
                SpimClkPol::LeadingEdgeRise,
                SpimClkPha::CaptureOnLeading,
                SpimCs::Cs0,
                0,
                0,
                None,
                FB_LEN + 64,
                FB_LEN + 64,
                None,
                None,
            )
            .ok_or(xous::Error::OutOfMemory)?
        };
        spim.set_endianness(SpimEndian::MsbFirst);

        let mut oled = Self {
            spim,
            faulted: false,
            iox,
            fb: [0u8; FB_LEN],
        };

        // Hardware reset pulse on PC12 (active-low)
        oled.iox
            .set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::High);
        tt.sleep_ms(10)?;
        oled.iox
            .set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::Low);
        tt.sleep_ms(20)?;
        oled.iox
            .set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::High);
        tt.sleep_ms(20)?;

        // Standard SSD1309 128x64 initialization sequence
        let init_cmds: &[u8] = &[
            0xAE, // Display OFF
            0xD5, 0x80, // Display clock divide ratio / oscillator freq
            0xA8, 0x3F, // Multiplex ratio = 64 (0x3F)
            0xD3, 0x00, // Display offset = 0
            0x40, // Start line = 0
            0xA1, // Segment remap: col 127 -> SEG0
            0xC8, // COM scan direction: remapped (top to bottom)
            0xDA, 0x12, // COM pins hardware config
            0x81, 0xCF, // Contrast control (bright)
            0xD9, 0xF1, // Pre-charge period
            0xDB, 0x40, // VCOMH deselect level
            0x20, 0x00, // Horizontal addressing mode
            0xA4, // Resume to RAM content display
            0xA6, // Normal display (non-inverted)
            0xAF, // Display ON
        ];
        oled.transfer(IoxValue::Low, init_cmds)?;
        Ok(oled)
    }

    fn transfer(&mut self, dc: IoxValue, bytes: &[u8]) -> Result<(), xous::Error> {
        // After a timeout, the SPI engine may still be busy. Leave DC unchanged
        // until the device is restarted.
        if self.faulted {
            return Err(xous::Error::InternalError);
        }
        self.iox.set_gpio_pin_value(SPI_PORT, PIN_DC, dc);
        let result = self
            .spim
            .txrx_data_async(bytes, true, false)
            .and_then(|()| self.spim.txrx_await(false).map(|_| ()));
        self.faulted = result.is_err();
        result
    }

    pub fn clear(&mut self) {
        self.fb.fill(0);
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, on: bool) {
        if x >= OLED_W || y >= OLED_H {
            return;
        }
        let idx = (y / 8) * OLED_W + x;
        let bit = 1u8 << (y % 8);
        if on {
            self.fb[idx] |= bit;
        } else {
            self.fb[idx] &= !bit;
        }
    }

    pub fn draw_border(&mut self) {
        for x in 0..OLED_W {
            self.set_pixel(x, 0, true);
            self.set_pixel(x, OLED_H - 1, true);
        }
        for y in 0..OLED_H {
            self.set_pixel(0, y, true);
            self.set_pixel(OLED_W - 1, y, true);
        }
    }

    pub fn draw_text(&mut self, x: usize, y: usize, text: &str) {
        self.draw_glyphs(x, y, text, glyph_5x7);
    }

    fn draw_glyphs(&mut self, mut x: usize, y: usize, text: &str, glyph_for: fn(u8) -> [u8; 5]) {
        for ch in text.bytes().take(OLED_W.div_ceil(6)) {
            let glyph = glyph_for(ch);
            for (col_idx, &col_bits) in glyph.iter().enumerate() {
                for row in 0..7 {
                    if (col_bits >> row) & 1 != 0 {
                        self.set_pixel(x + col_idx, y + row, true);
                    }
                }
            }
            x += 6;
        }
    }

    pub fn fill_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, on: bool) {
        for y in y0..y0.saturating_add(h).min(OLED_H) {
            for x in x0..x0.saturating_add(w).min(OLED_W) {
                self.set_pixel(x, y, on);
            }
        }
    }

    pub fn draw_text_2x(&mut self, mut x: usize, y: usize, text: &str) {
        for ch in text.bytes() {
            let glyph = glyph_5x7(ch);
            for (col_idx, &col_bits) in glyph.iter().enumerate() {
                for row in 0..7 {
                    if (col_bits >> row) & 1 != 0 {
                        self.fill_rect(x + col_idx * 2, y + row * 2, 2, 2, true);
                    }
                }
            }
            x += 12;
        }
    }

    pub fn draw_shield(&mut self, x0: usize, y0: usize, locked: bool) {
        // Crisp 11x13 hardware-key shield icon
        let rows: [u16; 13] = [
            0b00111111100,
            0b01111111110,
            0b11000000011,
            0b11001110011,
            0b11010001011,
            0b11010001011,
            0b11001110011,
            0b11000100011,
            0b01100100110,
            0b00110001100,
            0b00011011000,
            0b00001110000,
            0b00000100000,
        ];
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..11 {
                let on = ((bits >> (10 - rx)) & 1) != 0;
                if on {
                    self.set_pixel(x0 + rx, y0 + ry, true);
                }
            }
        }
        if locked {
            self.fill_rect(x0 + 4, y0 + 5, 3, 3, true);
        }
    }

    pub fn draw_wave_bars(&mut self, y_bottom: usize, phase: usize) {
        // 16-entry integer sine-like wave (heights 2..14 px) for zero-float smooth animation
        const WAVE: [usize; 16] = [2, 4, 7, 10, 13, 14, 13, 10, 7, 4, 2, 3, 6, 9, 11, 8];
        let bar_count = 20;
        let start_x = 6;
        for i in 0..bar_count {
            let h = WAVE[(i + phase) % WAVE.len()];
            let x = start_x + i * 6;
            let y0 = y_bottom.saturating_sub(h);
            self.fill_rect(x, y0, 4, h, true);
        }
    }

    pub fn flush(&mut self) -> Result<(), xous::Error> {
        let addr_cmds: &[u8] = &[
            0x21, 0x00, 0x7F, // Column range 0..127
            0x22, 0x00, 0x07, // Page range 0..7
        ];
        self.transfer(IoxValue::Low, addr_cmds)?;
        // Copy out to avoid overlapping borrow of self.fb
        let frame = self.fb;
        self.transfer(IoxValue::High, &frame)
    }

    pub fn render_boot(&mut self) -> Result<(), xous::Error> {
        self.clear();
        self.draw_border();
        self.draw_shield(10, 10, true);
        self.draw_text_2x(28, 10, "SIGNET");
        self.draw_text(28, 34, "STARTING");
        self.flush()
    }

    pub fn render_idle(&mut self, armed: bool, spent_micro_usdc: u64) -> Result<(), xous::Error> {
        self.clear();
        self.draw_border();
        self.draw_shield(10, 7, !armed);
        self.draw_text_2x(28, 7, "SIGNET");
        self.draw_text(10, 29, if armed { "ARMED" } else { "KILL SWITCH" });
        self.draw_text(10, 41, "USDC SPENT");
        let dollars = spent_micro_usdc / 1_000_000;
        let fraction = spent_micro_usdc % 1_000_000;
        self.draw_text(2, 51, &format!("{dollars}.{fraction:06}"));
        self.flush()
    }

    /// The caller supplies one review page of up to `REVIEW_PAGE_BYTES` display bytes.
    #[allow(clippy::too_many_arguments)]
    pub fn render_challenge(
        &mut self,
        tier: &str,
        armed: bool,
        line_idx: usize,
        total_lines: usize,
        line: &str,
        scrolled: bool,
        confirm_code: [u8; 2],
        dialed: [Option<char>; 2],
        wheel_char: char,
    ) -> Result<(), xous::Error> {
        self.clear();
        self.draw_border();
        let armed_label = if armed { "ARMED" } else { "KILL SWITCH" };
        self.draw_text(4, 3, &format!("{tier} {armed_label}"));
        let page = if total_lines == 0 { 0 } else { line_idx + 1 };
        self.draw_text(4, 12, &format!("REVIEW {page}/{total_lines}"));
        for (row, chunk) in line
            .as_bytes()
            .chunks(REVIEW_COLUMNS)
            .take(REVIEW_ROWS)
            .enumerate()
        {
            self.draw_glyphs(
                4,
                22 + row * 8,
                &String::from_utf8_lossy(chunk),
                review_glyph,
            );
        }

        let hint = match (tier, scrolled) {
            ("T1", _) => String::from("OK / DENY"),
            (_, false) => String::from("TURN TO REVIEW"),
            ("T2", true) => String::from("HOLD OK / DENY"),
            ("T3", true) => {
                let [target_a, target_b] = confirm_code.map(char::from);
                let [a, b] = dialed.map(|digit| digit.unwrap_or('_'));
                if dialed.iter().all(Option::is_some) {
                    format!("{target_a}{target_b} [{a}{b}] OK TO SEND")
                } else {
                    format!("{target_a}{target_b} [{a}{b}] TURN:{wheel_char} OK")
                }
            }
            _ => String::new(),
        };
        self.draw_text(4, 56, &hint);
        self.flush()
    }

    pub fn render_result(&mut self, decision: &str, tier: &str) -> Result<(), xous::Error> {
        self.clear();
        self.draw_border();
        self.draw_shield(8, 6, decision != "ALLOW");
        self.draw_text(28, 8, &format!("{tier} DECISION"));
        if decision == "KILL_SWITCH" {
            self.draw_text_2x(8, 25, "KILL");
            self.draw_text_2x(8, 42, "SWITCH");
        } else {
            self.draw_text_2x(8, 27, decision);
        }
        self.flush()
    }
}

/// Compact 5x7 uppercase + digit + punctuation bitmap font (LSB = top row).
fn glyph_5x7(c: u8) -> [u8; 5] {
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
fn review_glyph(c: u8) -> [u8; 5] {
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
