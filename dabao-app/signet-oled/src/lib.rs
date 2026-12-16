//! SSD1309 framebuffer and SPI2 transport for the Dabao wiring in docs/HARDWARE_PINOUT.md.

use bao1x_api::iox::IoxHal;
use bao1x_api::{
    IoSetup, IoxDir, IoxDriveStrength, IoxEnable, IoxFunction, IoxPort, IoxValue, PeriphId,
    SpimChannel, UdmaGlobalConfig,
};
use bao1x_hal::udma::{Spim, SpimClkPha, SpimClkPol, SpimCs, SpimEndian};
use bao1x_hal_service::{ClockManager, UdmaGlobal};
use signet_proto::{
    bit_sprites::BitAnimState,
    oled_scene::{glyph_5x7, Scene},
};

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
pub const REVIEW_PAGE_BYTES: usize = signet_proto::oled_scene::REVIEW_PAGE_BYTES;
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

    /// Draw the shared, allocation-free framebuffer used by host PNG previews.
    pub fn render_scene(
        &mut self,
        scene: &signet_proto::oled_scene::Scene<'_>,
    ) -> Result<(), xous::Error> {
        signet_proto::oled_scene::render(&mut self.fb, scene);
        self.flush()
    }

    /// Read only after a successful flush to mirror exactly the bytes sent to
    /// the OLED, including text, progress, code dial, budget and all borders.
    pub fn framebuffer(&self) -> &signet_proto::oled_scene::Framebuffer {
        &self.fb
    }

    pub fn render_boot(&mut self, tt: &ticktimer::Ticktimer) -> Result<(), xous::Error> {
        // docs/brand/cipher-lockup.svg (same path as cipher.svg), alpha trimmed,
        // 116 × 20 at 35% coverage. One column per word, top pixel in bit 0.
        const LOCKUP: [u32; 116] = [
            0x80000, 0x400f8, 0x601fc, 0x603fe, 0x603fe, 0x607ef, 0x607c7, 0x60f87, 0xe0f87,
            0xe0f87, 0xe1f07, 0x71f06, 0x7fe06, 0x3fe06, 0x3fc06, 0x1f803, 0x00000, 0x00000,
            0x00000, 0x00000, 0x00000, 0xc0003, 0xc0003, 0xfffff, 0xfffff, 0xfffff, 0xc0003,
            0xc0003, 0x00000, 0x00000, 0x00000, 0x00000, 0x00000, 0x07fe0, 0x1fff0, 0x3fff8,
            0x3c03c, 0x7000e, 0x60006, 0xc0002, 0xc0003, 0xc0003, 0x80003, 0xc0003, 0xc0003,
            0xc0803, 0xc0803, 0x7f806, 0x7f81e, 0x7f81e, 0x01800, 0x00800, 0x00000, 0x00000,
            0x00000, 0x00000, 0x80003, 0xc0003, 0xc0003, 0xfffff, 0xc000f, 0xc000f, 0x8003e,
            0x0007c, 0x001f0, 0x003e0, 0x00f80, 0x01f00, 0x07e00, 0x0f800, 0x1f003, 0x7c003,
            0xfffff, 0x7ffff, 0x00003, 0x00003, 0x00000, 0x00000, 0x00000, 0x00000, 0xc0003,
            0xc0003, 0xfffff, 0xfffff, 0xfffff, 0xc0603, 0xc0603, 0xc0603, 0xc0603, 0xc0603,
            0xc1f83, 0xc1f83, 0xc0003, 0xc001f, 0xf8000, 0x18000, 0x00000, 0x00000, 0x00000,
            0x0001f, 0x00003, 0x00003, 0x00003, 0x80003, 0xc0003, 0xc0003, 0xfffff, 0xfffff,
            0xfffff, 0xc0003, 0xc0003, 0x80003, 0x00003, 0x00003, 0x00007, 0x0001f,
        ];
        // Pixel-snapped anticipation, then a faster ease-out to the left margin.
        const SLIDE: [usize; 29] = [
            56, 57, 58, 59, 61, 63, 65, 67, 69, 71, 73, 75, 76, 77, 78, 78, 67, 57, 48, 40, 33, 27,
            21, 16, 12, 9, 7, 6, 6,
        ];
        let start = tt.elapsed_ms();
        for frame in 0..=38 {
            self.clear();
            let x = SLIDE.get(frame).copied().unwrap_or(6);
            let y = 22 - frame.saturating_sub(15).min(11);
            for (col, bits) in LOCKUP.iter().enumerate() {
                let left = if col < 16 {
                    x + col
                } else if frame >= 16 && col + 6 >= x + 20 {
                    col + 6
                } else {
                    continue;
                };
                for row in 0..20 {
                    self.set_pixel(left, y + row, bits & (1 << row) != 0);
                }
            }
            if frame > 28 {
                let half = (frame - 28).min(9) * 6;
                self.fill_rect(64 - half, 39, half * 2, 1, true);
            }
            if frame == 38 {
                self.draw_text(14, 47, "BAOCHIP-1X");
                self.fill_rect(81, 50, 2, 2, true);
                self.draw_text(92, 47, "XOUS");
            }
            self.flush()?;
            // Absolute deadlines include SPI transfer time in the frame budget.
            let deadline = if frame == 38 {
                3000
            } else {
                400 + frame as u64 * 32
            };
            let remaining = (start + deadline).saturating_sub(tt.elapsed_ms());
            if remaining > 0 {
                tt.sleep_ms(remaining as usize)?;
            }
        }
        Ok(())
    }

    pub fn render_idle(&mut self, armed: bool, spent_micro_usdc: u64) -> Result<(), xous::Error> {
        self.render_scene(&Scene {
            armed,
            spent_micro_usdc,
            ..Scene::default()
        })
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
        self.render_scene(&Scene {
            state: if tier == "T3" {
                BitAnimState::T3Escalation
            } else {
                BitAnimState::Review
            },
            tier,
            armed,
            review_text: line,
            scroll_idx: if total_lines == 0 {
                0
            } else {
                line_idx.saturating_add(1).min(u16::MAX as usize) as u16
            },
            scroll_total: total_lines.min(u16::MAX as usize) as u16,
            scrolled,
            confirm_code,
            dialed,
            wheel_char,
            ..Scene::default()
        })
    }

    pub fn render_result(&mut self, decision: &str, tier: &str) -> Result<(), xous::Error> {
        self.render_scene(&Scene {
            state: match decision {
                "ALLOW" => BitAnimState::Approved,
                "KILL_SWITCH" => BitAnimState::Stopped,
                _ => BitAnimState::Denied,
            },
            tier,
            ..Scene::default()
        })
    }
}
