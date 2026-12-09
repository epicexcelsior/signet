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

use bao1x_hal_service::Hal;
use signet_oled::{Ssd1309, OLED_W};
use usb_bao1x::UsbHid;

mod usb_log;
use usb_log::usb_log;

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    log::info!("oled-smoke started (PID={})", xous::process::id());

    signet_oled::wait_for_hal();
    let hal = Hal::new();
    hal.set_preemption(true);

    let tt = ticktimer::Ticktimer::new().unwrap();
    let usb = UsbHid::new();

    tt.sleep_ms(200).ok();
    let mut oled = Ssd1309::init(&tt).expect("oled-smoke: SPI2 initialization failed");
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
        oled.flush().expect("oled-smoke: SPI2 flush failed");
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

        oled.flush().expect("oled-smoke: SPI2 flush failed");

        if frame % 20 == 0 {
            let msg = format!("SIGNET OLED-SMOKE: SSD1309 SPI2 LIVE frame={}\r\n", frame);
            log::info!("{}", msg.trim());
            usb_log(&usb, &msg);
        }

        frame = frame.wrapping_add(1);
        tt.sleep_ms(70).ok();
    }
}
