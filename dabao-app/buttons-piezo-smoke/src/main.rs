//! Step 3 tests only the PC7/PB1 buttons and PB2 piezo.

use bao1x_hal_service::Hal;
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

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    Hal::new().set_preemption(true);
    let tt = ticktimer::Ticktimer::new().unwrap();
    let usb = UsbHid::new();
    let buttons = Buttons::new(&tt);
    let mut state = buttons.start_tracking(tt.elapsed_ms());
    report(&usb, "SIGNET BUTTONS-PIEZO-SMOKE READY");

    loop {
        let (ok, deny) = buttons.poll(&mut state, tt.elapsed_ms());
        match deny {
            Some(ButtonEvent::Press) => {
                report(&usb, "DENY PRESS");
                buttons.chirp(true, false);
            }
            Some(ButtonEvent::Release { .. }) => report(&usb, "DENY RELEASE"),
            _ => {}
        }
        match ok {
            Some(ButtonEvent::Press) => {
                report(&usb, "OK PRESS");
                buttons.chirp(false, false);
            }
            Some(ButtonEvent::Hold) => {
                report(&usb, "OK HOLD");
                buttons.chirp(false, true);
            }
            Some(ButtonEvent::Release { .. }) => report(&usb, "OK RELEASE"),
            None => {}
        }
        tt.sleep_ms(5)
            .expect("buttons-piezo-smoke: poll delay failed");
    }
}
