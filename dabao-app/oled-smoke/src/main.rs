//! Signet Step 2 — Isolated SSD1309 4-Wire SPI2 Smoke Test for CrossBar Dabao.
//!
//! Hardware pinout (locked in `docs/HARDWARE_PINOUT.md`, matching `baosec` SPI2):
//! - `PC0`  (Pin 14) -> OLED Pin 7  (`D0` / SCLK)  [AF2: SPIM_CLK_B[2]]
//! - `PC1`  (Pin 12) -> OLED Pin 8  (`D1` / MOSI)  [AF2: SPIM_SD0_B[2]]
//! - `PC2`  (Pin 11) -> OLED Pin 4  (`A0` / DC)    [GPIO Output]
//! - `PC3`  (Pin 10) -> OLED Pin 15 (`CS`)         [AF2: SPIM_CSN0_B[2]]
//! - `PC12` (Pin 2)  -> OLED Pin 16 (`RST`)        [GPIO Output, active-low]
//! - `3.3V` (Pin 36) -> OLED Pin 2  (`VDD`)
//! - `GND`  (Pin 13) -> OLED Pin 1  (`VSS`)

use bao1x_api::iox::IoxHal;
use bao1x_api::{
    IoGpio, IoSetup, IoxDir, IoxDriveStrength, IoxEnable, IoxFunction, IoxPort, IoxValue, PeriphId,
    SpimChannel, UdmaGlobalConfig,
};
use bao1x_hal::udma::{Spim, SpimClkPha, SpimClkPol, SpimCs, SpimEndian};
use bao1x_hal_service::{ClockManager, Hal, UdmaGlobal};
use usb_bao1x::{UsbDeviceState, UsbHid};

const OLED_W: usize = 128;
const OLED_H: usize = 64;
const OLED_PAGES: usize = OLED_H / 8;
const FB_LEN: usize = OLED_W * OLED_PAGES; // 1024 bytes

const SPI_PORT: IoxPort = IoxPort::PC;
const PIN_SCLK: u8 = 0; // PC0
const PIN_MOSI: u8 = 1; // PC1
const PIN_DC: u8 = 2; // PC2 (A0)
const PIN_CS: u8 = 3; // PC3
const PIN_RST: u8 = 12; // PC12

struct Ssd1309 {
    spim: Spim,
    iox: IoxHal,
    fb: [u8; FB_LEN],
}

impl Ssd1309 {
    fn init(tt: &ticktimer::Ticktimer) -> Self {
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
        log::info!("oled-smoke: perclk={} Hz, configuring SPI2 @ 2 MHz", perclk);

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
            .expect("oled-smoke: Spim::new(Channel2) failed to allocate IFRAM")
        };
        spim.set_endianness(SpimEndian::MsbFirst);

        let mut oled = Self {
            spim,
            iox,
            fb: [0u8; FB_LEN],
        };

        // Hardware reset pulse on PC12 (active-low)
        oled.iox.set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::High);
        tt.sleep_ms(10).ok();
        oled.iox.set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::Low);
        tt.sleep_ms(20).ok();
        oled.iox.set_gpio_pin_value(SPI_PORT, PIN_RST, IoxValue::High);
        tt.sleep_ms(20).ok();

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
        oled.send_commands(init_cmds);
        oled
    }

    fn send_commands(&mut self, cmds: &[u8]) {
        self.iox.set_gpio_pin_value(SPI_PORT, PIN_DC, IoxValue::Low);
        self.spim.txrx_data_async(cmds, true, false);
        self.spim.txrx_await(false).expect("SPI2 cmd txrx timeout");
    }

    fn send_data(&mut self, data: &[u8]) {
        self.iox.set_gpio_pin_value(SPI_PORT, PIN_DC, IoxValue::High);
        self.spim.txrx_data_async(data, true, false);
        self.spim.txrx_await(false).expect("SPI2 data txrx timeout");
    }

    fn clear(&mut self) {
        self.fb.fill(0);
    }

    fn set_pixel(&mut self, x: usize, y: usize, on: bool) {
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

    fn draw_border(&mut self) {
        for x in 0..OLED_W {
            self.set_pixel(x, 0, true);
            self.set_pixel(x, OLED_H - 1, true);
        }
        for y in 0..OLED_H {
            self.set_pixel(0, y, true);
            self.set_pixel(OLED_W - 1, y, true);
        }
    }

    fn draw_text(&mut self, mut x: usize, y: usize, text: &str) {
        for ch in text.bytes() {
            let glyph = glyph_5x7(ch);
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

    fn fill_rect(&mut self, x0: usize, y0: usize, w: usize, h: usize, on: bool) {
        for y in y0..(y0 + h).min(OLED_H) {
            for x in x0..(x0 + w).min(OLED_W) {
                self.set_pixel(x, y, on);
            }
        }
    }

    fn draw_text_2x(&mut self, mut x: usize, y: usize, text: &str) {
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

    fn draw_shield(&mut self, x0: usize, y0: usize, locked: bool) {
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

    fn draw_wave_bars(&mut self, y_bottom: usize, phase: usize) {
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

    fn flush(&mut self) {
        let addr_cmds: &[u8] = &[
            0x21, 0x00, 0x7F, // Column range 0..127
            0x22, 0x00, 0x07, // Page range 0..7
        ];
        self.send_commands(addr_cmds);
        // Copy out to avoid overlapping borrow of self.fb
        let frame = self.fb;
        self.send_data(&frame);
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
        b'K' => [0x7F, 0x08, 0x14, 0x22, 0x41],
        b'L' => [0x7F, 0x40, 0x40, 0x40, 0x40],
        b'M' => [0x7F, 0x02, 0x0C, 0x02, 0x7F],
        b'N' => [0x7F, 0x04, 0x08, 0x10, 0x7F],
        b'O' => [0x3E, 0x41, 0x41, 0x41, 0x3E],
        b'P' => [0x7F, 0x09, 0x09, 0x09, 0x06],
        b'R' => [0x7F, 0x09, 0x19, 0x29, 0x46],
        b'S' => [0x46, 0x49, 0x49, 0x49, 0x31],
        b'T' => [0x01, 0x01, 0x7F, 0x01, 0x01],
        b'U' => [0x3F, 0x40, 0x40, 0x40, 0x3F],
        b'V' => [0x1F, 0x20, 0x40, 0x20, 0x1F],
        b'W' => [0x3F, 0x40, 0x38, 0x40, 0x3F],
        b'X' => [0x63, 0x14, 0x08, 0x14, 0x63],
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
        _ => [0x00, 0x00, 0x00, 0x00, 0x00],
    }
}

fn usb_log(usb: &UsbHid, line: &str) {
    if usb.status() == UsbDeviceState::Configured {
        let bytes = line.as_bytes();
        let mut off = 0usize;
        let mut retries = 0usize;
        while off < bytes.len() && retries < 64 {
            match usb.serial_send(&bytes[off..]) {
                Ok(0) => {
                    retries += 1;
                    xous::yield_slice();
                }
                Ok(n) => {
                    off += n;
                    retries = 0;
                }
                Err(_) => break,
            }
        }
    }
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    log::info!("oled-smoke started (PID={})", xous::process::id());

    let hal = Hal::new();
    hal.set_preemption(true);

    let tt = ticktimer::Ticktimer::new().unwrap();
    let usb = UsbHid::new();

    tt.sleep_ms(200).ok();
    let mut oled = Ssd1309::init(&tt);
    log::info!("oled-smoke: SSD1309 SPI2 initialized cleanly");

    // Scene 1: Smooth horizontal boot splash sweep (~1.4s)
    for step in 0..=24usize {
        oled.clear();
        oled.draw_border();
        oled.draw_shield(10, 8, step >= 18);
        oled.draw_text_2x(28, 8, "SIGNET");
        oled.draw_text(14, 28, "BAOCHIP-1X XOUS");
        // Progress bar frame + animated fill
        let bar_x = 12;
        let bar_y = 42;
        let bar_w = 104;
        for x in bar_x..(bar_x + bar_w) {
            oled.set_pixel(x, bar_y, true);
            oled.set_pixel(x, bar_y + 10, true);
        }
        for y in bar_y..=(bar_y + 10) {
            oled.set_pixel(bar_x, y, true);
            oled.set_pixel(bar_x + bar_w - 1, y, true);
        }
        let fill_w = (bar_w - 4) * step / 24;
        oled.fill_rect(bar_x + 2, bar_y + 2, fill_w, 7, true);
        oled.flush();
        tt.sleep_ms(55).ok();
    }
    tt.sleep_ms(350).ok();

    // Scene 2: Live animated hardware terminal loop (~14 FPS)
    let mut frame: u32 = 0;
    loop {
        let phase = frame as usize;
        oled.clear();
        oled.draw_border();

        // Top header bar with pulsing live dot
        oled.draw_shield(5, 4, true);
        oled.draw_text(20, 6, "SIGNET DABAO");
        if (phase / 4) % 2 == 0 {
            oled.fill_rect(116, 6, 6, 6, true);
        } else {
            // Hollow dot on alternate beat
            oled.fill_rect(116, 6, 6, 6, true);
            oled.fill_rect(118, 8, 2, 2, false);
        }
        for x in 3..(OLED_W - 3) {
            oled.set_pixel(x, 19, true);
        }

        // Status lines
        oled.draw_text(8, 23, "SSD1309 SPI2 LIVE");
        oled.draw_text(8, 33, "3.3V STEP 2 PASS");

        // Smooth animated bottom equalizer wave
        oled.draw_wave_bars(59, phase);

        // Sliding scanner pixel along bottom border
        let scan_x = 4 + ((phase * 4) % (OLED_W - 12));
        oled.fill_rect(scan_x, 61, 6, 2, true);

        oled.flush();

        if frame % 20 == 0 {
            let msg = format!("SIGNET OLED-SMOKE: SSD1309 SPI2 LIVE frame={}\r\n", frame);
            log::info!("{}", msg.trim());
            usb_log(&usb, &msg);
        }

        frame = frame.wrapping_add(1);
        tt.sleep_ms(70).ok();
    }
}
