//! Guided on-screen Step 3 + Step 4 bench verification on the full 830-point breadboard:
//! Initializes OLED FIRST so every hardware init stage and test instruction appears live on-screen.

use bao1x_hal_service::Hal;
use signet_oled::Ssd1309;
use usb_bao1x::UsbHid;

#[path = "../../buttons-piezo-smoke/src/controls.rs"]
mod buttons_ctl;
#[path = "../../encoder-switch-smoke/src/controls.rs"]
mod encoder_ctl;
#[path = "../../encoder-switch-smoke/src/state.rs"]
mod encoder_state;
#[path = "../../oled-smoke/src/usb_log.rs"]
mod usb_log;

use buttons_ctl::{ButtonEvent, Buttons};
use encoder_ctl::{Encoder, StopSwitch};
use encoder_state::SmokeState;
use usb_log::usb_log;

fn report(usb: &UsbHid, event: &str) {
    log::info!("{event}");
    usb_log(usb, &format!("{event}\r\n"));
}

fn draw_stage(oled: &mut Ssd1309, stage: &str, detail: &str) {
    oled.clear();
    oled.draw_border();
    oled.draw_text(8, 6, "SIGNET HW BENCH");
    oled.draw_text(8, 24, stage);
    oled.draw_text(8, 38, detail);
    oled.flush().ok();
}

#[allow(clippy::too_many_arguments)]
fn render_wizard(
    oled: &mut Ssd1309,
    enc: &SmokeState,
    bio_err: Option<&str>,
    done_ok: bool,
    done_hold: bool,
    done_deny: bool,
    done_sw: bool,
    done_cw: bool,
    done_ccw: bool,
    last_event: &str,
) {
    oled.clear();
    oled.draw_border();

    let next_prompt = if !done_ok {
        "> 1. TAP OK (PC7)"
    } else if !done_hold {
        "> 2. HOLD OK >1S"
    } else if !done_deny {
        "> 3. TAP DENY (PB1)"
    } else if !done_sw {
        if enc.armed {
            "> 4. FLIP SW OPEN"
        } else {
            "> 4. FLIP SW ARMED"
        }
    } else if !enc.armed {
        "KILL SW LOCKED! ARM"
    } else if !done_cw || !done_ccw {
        "> 5. TURN DIAL +- "
    } else {
        "ALL PASS! READY!"
    };

    oled.draw_text(4, 3, next_prompt);
    for x in 3..125 {
        oled.set_pixel(x, 12, true);
    }

    let sw_tag = if enc.armed { "ARM" } else { "KIL" };
    let chk = |b: bool| if b { 'X' } else { '.' };
    oled.draw_text(
        4,
        15,
        &format!(
            "[{}]OK [{}]HLD [{}]DNY",
            chk(done_ok),
            chk(done_hold),
            chk(done_deny)
        ),
    );
    oled.draw_text(
        4,
        25,
        &format!(
            "[{}]SW:{} [{}]CW [{}]CC",
            chk(done_sw),
            sw_tag,
            chk(done_cw),
            chk(done_ccw)
        ),
    );

    if let Some(err) = bio_err {
        oled.draw_text(4, 36, &format!("BIO:{err}"));
    } else {
        oled.draw_text(4, 36, &format!("POS:{:+} {}", enc.pos, last_event));
    }

    if !enc.armed {
        oled.draw_text(4, 46, "KILL SWITCH LOCKED");
    } else {
        oled.draw_text(4, 46, last_event);
    }

    oled.fill_rect(6, 55, 116, 6, true);
    oled.fill_rect(7, 56, 114, 4, false);
    oled.fill_rect(8 + enc.scroll_idx as usize * 7, 56, 7, 4, true);

    oled.flush().ok();
}

fn main() -> ! {
    log_server::init_wait().unwrap();
    log::set_max_level(log::LevelFilter::Info);
    signet_oled::wait_for_hal();
    let hal = Hal::new();
    hal.set_preemption(true);
    let tt = ticktimer::Ticktimer::new().unwrap();
    let usb = UsbHid::new();

    // Step 1: Initialize verified OLED FIRST so every subsequent init stage is visible live!
    tt.sleep_ms(200).ok();
    let mut oled = Ssd1309::init(&tt).expect("bench-all-smoke: OLED SPI2 init failed");
    draw_stage(&mut oled, "1/4 OLED SPI2 OK", "INIT BUTTONS...");

    // Step 2: Buttons + Piezo
    let buttons = Buttons::new(&tt);
    draw_stage(&mut oled, "2/4 BTNS+PIEZO OK", "INIT KILL SW...");
    buttons.chirp(false, false);

    // Step 3: Kill Switch
    let stop = StopSwitch::new();
    draw_stage(&mut oled, "3/4 KILL SW OK", "INIT BIO CORE 0...");

    // Step 4: BIO Core 0 Quadrature Encoder (non-panicking so any error shows on OLED + USB)
    let (encoder, bio_err) = match Encoder::try_new() {
        Ok(e) => {
            draw_stage(&mut oled, "4/4 BIO CORE0 OK", "STARTING WIZARD...");
            (Some(e), None)
        }
        Err(err) => {
            draw_stage(&mut oled, "4/4 BIO ERROR:", &err);
            tt.sleep_ms(800).ok();
            (None, Some(err))
        }
    };

    if let Some(ref enc_hw) = encoder {
        while enc_hw.poll().is_some() {}
    }

    let initial_armed = stop.armed();
    let mut enc = SmokeState::new(initial_armed);
    let mut btn_state = buttons.start_tracking(tt.elapsed_ms());
    let mut done_ok = false;
    let mut done_hold = false;
    let mut done_deny = false;
    let mut seen_armed = initial_armed;
    let mut seen_kill = !initial_armed;
    let mut done_cw = false;
    let mut done_ccw = false;
    let mut last_event = String::from("FOLLOW TOP LINE");
    let mut last_hb_ms = 0u64;

    render_wizard(
        &mut oled,
        &enc,
        bio_err.as_deref(),
        done_ok,
        done_hold,
        done_deny,
        seen_armed && seen_kill,
        done_cw,
        done_ccw,
        &last_event,
    );
    report(&usb, "SIGNET BENCH-ALL-SMOKE READY");

    loop {
        let now_ms = tt.elapsed_ms();
        let mut dirty = false;

        let armed = stop.armed();
        if enc.set_armed(armed) {
            if armed {
                seen_armed = true;
                last_event = String::from("SW -> ARMED");
            } else {
                seen_kill = true;
                last_event = String::from("SW -> KILL LOCK");
            }
            report(&usb, if armed { "ARMED" } else { "KILL_SWITCH" });
            if let Some(ref enc_hw) = encoder {
                while enc_hw.poll().is_some() {}
            }
            dirty = true;
        }

        let (ok, deny) = buttons.poll(&mut btn_state, now_ms);
        for (is_deny, event) in [(true, deny), (false, ok)] {
            let (line, label, chime) = match (is_deny, event) {
                (true, Some(ButtonEvent::Press)) => {
                    done_deny = true;
                    ("DENY PRESS", "DENY! DANGER", Some((true, false)))
                }
                (true, Some(ButtonEvent::Release { .. })) => ("DENY RELEASE", "DENY UP", None),
                (false, Some(ButtonEvent::Press)) => {
                    done_ok = true;
                    ("OK PRESS", "OK! CONFIRM", Some((false, false)))
                }
                (false, Some(ButtonEvent::Hold)) => {
                    done_hold = true;
                    ("OK HOLD", "OK HOLD! CHIME", Some((false, true)))
                }
                (false, Some(ButtonEvent::Release { .. })) => ("OK RELEASE", "OK UP", None),
                _ => continue,
            };
            last_event = String::from(label);
            render_wizard(
                &mut oled,
                &enc,
                bio_err.as_deref(),
                done_ok,
                done_hold,
                done_deny,
                seen_armed && seen_kill,
                done_cw,
                done_ccw,
                &last_event,
            );
            report(&usb, line);
            if let Some((d, h)) = chime {
                buttons.chirp(d, h);
            }
            dirty = false;
        }

        if let Some(ref enc_hw) = encoder {
            if let Some(delta) = enc_hw.poll() {
                match delta {
                    1 | -1 if enc.detent(delta) => {
                        let direction = if delta == 1 {
                            done_cw = true;
                            "CW"
                        } else {
                            done_ccw = true;
                            "CCW"
                        };
                        last_event = format!("{direction} ({delta:+})");
                        report(&usb, &format!("{direction} pos={} ({delta:+})", enc.pos));
                        dirty = true;
                    }
                    1 | -1 => {}
                    _ => log::warn!("bench-all-smoke: unexpected FIFO0 word {delta:#010x}"),
                }
            }
        }

        if dirty {
            render_wizard(
                &mut oled,
                &enc,
                bio_err.as_deref(),
                done_ok,
                done_hold,
                done_deny,
                seen_armed && seen_kill,
                done_cw,
                done_ccw,
                &last_event,
            );
        }

        if now_ms.saturating_sub(last_hb_ms) >= 1000 {
            last_hb_ms = now_ms;
            let sw = if enc.armed { "ARMED" } else { "KILL_SWITCH" };
            let ok_lvl = if buttons.ok_pressed() { "LOW" } else { "HIGH" };
            let deny_lvl = if buttons.deny_pressed() {
                "LOW"
            } else {
                "HIGH"
            };
            let bio_st = bio_err.as_deref().unwrap_or("OK");
            report(
                &usb,
                &format!(
                    "ALL-HW HB bio={bio_st} sw={sw} pos={} pc7={ok_lvl} pb1={deny_lvl} done=[ok={done_ok},hold={done_hold},deny={done_deny},sw={},cw={done_cw},ccw={done_ccw}]",
                    enc.pos,
                    seen_armed && seen_kill
                ),
            );
        }

        tt.sleep_ms(5).expect("bench-all-smoke: poll delay failed");
    }
}
