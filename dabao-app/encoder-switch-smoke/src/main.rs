//! Step 4 tests only the PC10/PC9 BIO encoder and PC8 stop switch.

use bao1x_hal_service::Hal;
use usb_bao1x::UsbHid;

mod controls;
#[path = "../../oled-smoke/src/usb_log.rs"]
mod usb_log;

use controls::{Encoder, StopSwitch};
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
    let stop = StopSwitch::new();
    let encoder = Encoder::new();
    let mut previous_armed = None;
    let mut pos = 0i64;
    report(&usb, "SIGNET ENCODER-SWITCH-SMOKE READY");

    loop {
        let armed = stop.armed();
        if previous_armed != Some(armed) {
            report(&usb, if armed { "ARMED" } else { "KILL_SWITCH" });
            previous_armed = Some(armed);
        }
        if let Some(delta) = encoder.poll() {
            match delta {
                1 | -1 => {
                    let direction = if delta == 1 { "CW" } else { "CCW" };
                    pos = pos.saturating_add(i64::from(delta));
                    report(&usb, &format!("{direction} pos={pos}"));
                }
                _ => log::warn!("encoder-switch-smoke: unexpected FIFO0 word {delta:#010x}"),
            }
        } else {
            tt.sleep_ms(5)
                .expect("encoder-switch-smoke: poll delay failed");
        }
    }
}
