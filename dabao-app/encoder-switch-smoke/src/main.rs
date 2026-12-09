//! Step 4 tests the PC10/PC9 BIO encoder and PC8 stop switch on the SPI2 OLED.

use bao1x_hal_service::Hal;
use signet_oled::Ssd1309;
use usb_bao1x::UsbHid;

mod controls;
mod state;
#[path = "../../oled-smoke/src/usb_log.rs"]
mod usb_log;

use controls::{Encoder, StopSwitch};
use state::SmokeState;
use usb_log::usb_log;

fn report(usb: &UsbHid, event: &str) {
    log::info!("{event}");
    usb_log(usb, &format!("{event}\r\n"));
}

fn render(oled: &mut Option<Ssd1309>, state: &SmokeState) {
    let Some(display) = oled else { return };
    display.clear();
    display.draw_border();
    if state.armed {
        display.draw_text(16, 3, "STEP 4 BIO+KILLSW");
        display.draw_shield(8, 14, false);
        display.draw_text(25, 16, "ARMED");
        let position = if state.pos == 0 {
            String::from("POS 0")
        } else {
            format!("POS {:+}", state.pos)
        };
        if position.len() <= 10 {
            display.draw_text_2x(6, 28, &position);
        } else {
            // Even the full i64 range fits when its sign/digits get their own row.
            display.draw_text(62, 16, "POS");
            display.draw_text(4, 30, &format!("{:+}", state.pos));
        }
        display.draw_text(
            6,
            44,
            match state.last_delta {
                1 => "LAST: +1 CW",
                -1 => "LAST: -1 CCW",
                _ => "TURN ALPS DIAL",
            },
        );
        display.fill_rect(6, 54, 116, 7, true);
        display.fill_rect(7, 55, 114, 5, false);
        // Wrap at either end so every detent moves the cursor, including at the edges.
        display.fill_rect(8 + state.scroll_idx as usize * 7, 55, 7, 5, true);
    } else {
        display.draw_text(31, 4, "KILL SWITCH");
        display.draw_shield(10, 23, true);
        display.draw_text_2x(30, 22, "LOCKED");
        display.draw_text(10, 43, "PC8 OPEN -> HALTED");
        display.draw_text(19, 54, "FLIP RED TO ARM");
    }
    if let Err(err) = display.flush() {
        log::warn!("encoder-switch-smoke: OLED transfer failed: {err:?}");
        *oled = None;
    }
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    signet_oled::wait_for_hal();
    let hal = Hal::new();
    hal.set_preemption(true);
    let tt = ticktimer::Ticktimer::new().unwrap();
    let usb = UsbHid::new();
    tt.sleep_ms(200).ok();
    let stop = StopSwitch::new();
    let encoder = Encoder::new();
    let mut oled_err: Option<xous::Error> = None;
    let mut oled = match Ssd1309::init(&tt) {
        Ok(o) => Some(o),
        Err(e) => {
            log::warn!("encoder-switch-smoke: OLED initialization failed: {e:?}");
            oled_err = Some(e);
            None
        }
    };
    // Discard input queued during initialization before starting the live readout.
    while encoder.poll().is_some() {}
    let mut state = SmokeState::new(stop.armed());
    let mut last_hb_ms = 0u64;
    render(&mut oled, &state);
    report(&usb, "SIGNET ENCODER-SWITCH-SMOKE READY");
    report(&usb, if state.armed { "ARMED" } else { "KILL_SWITCH" });

    loop {
        let now_ms = tt.elapsed_ms();
        let armed = stop.armed();
        if state.set_armed(armed) {
            render(&mut oled, &state);
            report(&usb, if armed { "ARMED" } else { "KILL_SWITCH" });
            // Never replay detents captured while locked after switching back to ARMED.
            while encoder.poll().is_some() {}
            continue;
        }
        if let Some(delta) = encoder.poll() {
            match delta {
                1 | -1 if state.detent(delta) => {
                    render(&mut oled, &state);
                    let direction = if delta == 1 { "CW" } else { "CCW" };
                    report(&usb, &format!("{direction} pos={} ({delta:+})", state.pos));
                }
                1 | -1 => {} // Drain the FIFO while locked without changing the readout.
                _ => log::warn!("encoder-switch-smoke: unexpected FIFO0 word {delta:#010x}"),
            }
        } else {
            if now_ms.saturating_sub(last_hb_ms) >= 1000 {
                last_hb_ms = now_ms;
                let oled_status = if oled.is_some() {
                    String::from("OK")
                } else {
                    format!("ERR({oled_err:?})")
                };
                let sw = if state.armed { "ARMED" } else { "KILL_SWITCH" };
                report(
                    &usb,
                    &format!("STEP4 HB oled={oled_status} sw={sw} pos={}", state.pos),
                );
            }
            tt.sleep_ms(5)
                .expect("encoder-switch-smoke: poll delay failed");
        }
    }
}
