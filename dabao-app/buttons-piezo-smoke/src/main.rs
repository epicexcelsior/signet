//! Step 3 tests the PC7/PB1 buttons and PB2 piezo with the verified SPI2 OLED.

use bao1x_hal_service::Hal;
use signet_oled::Ssd1309;
use usb_bao1x::UsbHid;

mod controls;
#[path = "../../oled-smoke/src/usb_log.rs"]
mod usb_log;

use controls::{ButtonEvent, Buttons};
use usb_log::usb_log;

fn report(usb: &UsbHid, event: &str) {
    log::info!("{event}");
    usb_log(usb, &format!("{event}\r\n"));
}

fn render(oled: &mut Option<Ssd1309>, banner: &str, ok_count: u16, deny_count: u16, tone: &str) {
    let Some(display) = oled else { return };
    display.clear();
    display.draw_border();
    display.draw_text(10, 4, "STEP 3 BTN+PIEZO");
    display.draw_text_2x(6, 18, banner);
    display.draw_text(6, 36, &format!("OK:{ok_count}  DENY:{deny_count}"));
    display.draw_text(6, 46, tone);
    display.draw_text(4, 56, "PC7=OK PB1=DENY PB2");
    if let Err(err) = display.flush() {
        log::error!("buttons-piezo-smoke: OLED transfer failed: {err:?}");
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
    let buttons = Buttons::new(&tt);
    let mut oled_err: Option<xous::Error> = None;
    let mut oled = match Ssd1309::init(&tt) {
        Ok(o) => Some(o),
        Err(e) => {
            log::error!("buttons-piezo-smoke: OLED initialization failed: {e:?}");
            oled_err = Some(e);
            None
        }
    };
    let mut ok_count = 0u16;
    let mut deny_count = 0u16;
    render(&mut oled, "READY", ok_count, deny_count, "PRESS OK OR DENY");
    // Short boot chime proves PB2 piezo and app execution immediately on startup.
    buttons.chirp(false, false);
    let mut state = buttons.start_tracking(tt.elapsed_ms());
    let mut last_hb_ms = 0u64;
    report(&usb, "SIGNET BUTTONS-PIEZO-SMOKE READY");

    loop {
        let now_ms = tt.elapsed_ms();
        let (ok, deny) = buttons.poll(&mut state, now_ms);
        for (is_deny, event) in [(true, deny), (false, ok)] {
            let (line, banner, tone, chime) = match (is_deny, event) {
                (true, Some(ButtonEvent::Press)) => {
                    deny_count = deny_count.saturating_add(1);
                    ("DENY PRESS", "DENY!", "CHIME: DANGER", Some((true, false)))
                }
                (true, Some(ButtonEvent::Release { .. })) => {
                    ("DENY RELEASE", "DENY UP", "PRESS OK OR DENY", None)
                }
                (false, Some(ButtonEvent::Press)) => {
                    ok_count = ok_count.saturating_add(1);
                    (
                        "OK PRESS",
                        "OK PRESS",
                        "CHIME: CONFIRM",
                        Some((false, false)),
                    )
                }
                (false, Some(ButtonEvent::Hold)) => {
                    ("OK HOLD", "OK HOLD", "CHIME: CONFIRM", Some((false, true)))
                }
                (false, Some(ButtonEvent::Release { .. })) => {
                    ("OK RELEASE", "OK UP", "PRESS OK OR DENY", None)
                }
                _ => continue,
            };
            render(&mut oled, banner, ok_count, deny_count, tone);
            report(&usb, line);
            if let Some((deny, hold)) = chime {
                buttons.chirp(deny, hold);
            }
        }
        if now_ms.saturating_sub(last_hb_ms) >= 1000 {
            last_hb_ms = now_ms;
            let oled_status = if oled.is_some() {
                String::from("OK")
            } else {
                format!("ERR({oled_err:?})")
            };
            let ok_lvl = if buttons.ok_pressed() { "LOW" } else { "HIGH" };
            let deny_lvl = if buttons.deny_pressed() {
                "LOW"
            } else {
                "HIGH"
            };
            report(
                &usb,
                &format!(
                    "STEP3 HB oled={oled_status} pc7_ok={ok_lvl} pb1_deny={deny_lvl} ok={ok_count} deny={deny_count}"
                ),
            );
        }
        tt.sleep_ms(5)
            .expect("buttons-piezo-smoke: poll delay failed");
    }
}
