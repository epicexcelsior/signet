use bao1x_api::iox::IoxHal;
use bao1x_api::{IoSetup, IoxDir, IoxDriveStrength, IoxEnable, IoxFunction, IoxPort, IoxValue};
use ticktimer::Ticktimer;

#[path = "button_state.rs"]
mod button_state;
use button_state::Button;
pub use button_state::ButtonEvent;

const OK: (IoxPort, u8) = (IoxPort::PC, 7);
const DENY: (IoxPort, u8) = (IoxPort::PB, 1);
const PIEZO: (IoxPort, u8) = (IoxPort::PB, 2);

pub struct Buttons {
    iox: IoxHal,
    spins_per_ms: u32,
}

pub struct ButtonStates {
    ok: Button,
    deny: Button,
}

impl Buttons {
    pub fn new(tt: &Ticktimer) -> Self {
        let iox = IoxHal::new();
        for (port, pin) in [OK, DENY] {
            iox.setup_pin(
                port,
                pin,
                Some(IoxDir::Input),
                Some(IoxFunction::Gpio),
                Some(IoxEnable::Enable),
                Some(IoxEnable::Enable),
                None,
                None,
            );
        }
        iox.set_gpio_pin_value(PIEZO.0, PIEZO.1, IoxValue::Low);
        iox.setup_pin(
            PIEZO.0,
            PIEZO.1,
            Some(IoxDir::Output),
            Some(IoxFunction::Gpio),
            None,
            Some(IoxEnable::Disable),
            None,
            Some(IoxDriveStrength::Drive2mA),
        );
        Self {
            iox,
            spins_per_ms: calibrate_spin(tt),
        }
    }

    pub fn start_tracking(&self, now_ms: u64) -> ButtonStates {
        ButtonStates {
            ok: Button::new(self.pressed(OK), now_ms),
            deny: Button::new(self.deny_pressed(), now_ms),
        }
    }

    fn pressed(&self, (port, pin): (IoxPort, u8)) -> bool {
        self.iox.get_gpio_pin_value(port, pin) == IoxValue::Low
    }

    #[allow(dead_code)]
    pub fn ok_pressed(&self) -> bool {
        self.pressed(OK)
    }

    pub fn deny_pressed(&self) -> bool {
        self.pressed(DENY)
    }

    pub fn poll(
        &self,
        states: &mut ButtonStates,
        now_ms: u64,
    ) -> (Option<ButtonEvent>, Option<ButtonEvent>) {
        (
            states.ok.poll(self.pressed(OK), now_ms, true),
            states.deny.poll(self.deny_pressed(), now_ms, false),
        )
    }

    pub fn chirp(&self, deny: bool, hold: bool) {
        match (deny, hold) {
            (true, _) => {
                self.tone(625, 24); // 800 Hz -> 520 Hz, descending danger alarm
                self.tone(962, 18);
            }
            (false, true) => {
                self.tone(250, 60); // 2 kHz -> 2.6 kHz, rising hold confirmation
                self.tone(192, 90);
            }
            (false, false) => self.tone(250, 60), // 2 kHz, about 30 ms
        }
        self.iox.set_gpio_pin_value(PIEZO.0, PIEZO.1, IoxValue::Low);
    }

    fn tone(&self, half_period_us: u32, cycles: u32) {
        let spins = self.spins_per_ms * half_period_us / 1_000;
        for _ in 0..cycles {
            self.iox
                .set_gpio_pin_value(PIEZO.0, PIEZO.1, IoxValue::High);
            spin(spins);
            self.iox.set_gpio_pin_value(PIEZO.0, PIEZO.1, IoxValue::Low);
            spin(spins);
        }
    }
}

fn spin(count: u32) {
    for index in 0..count {
        std::hint::black_box(index);
    }
}

fn calibrate_spin(tt: &Ticktimer) -> u32 {
    // The Xous ticktimer reports whole milliseconds. Calibrate short busy waits
    // while the board is running so the GPIO can toggle twice per audio period.
    const BATCH: u32 = 4096;
    let start_ms = tt.elapsed_ms();
    let mut iterations = 0u32;
    loop {
        spin(BATCH);
        iterations = iterations.saturating_add(BATCH);
        let elapsed_ms = tt.elapsed_ms().saturating_sub(start_ms);
        if elapsed_ms >= 16 {
            return (iterations / elapsed_ms as u32).max(1);
        }
        if iterations >= 32_000_000 {
            return 20_000;
        }
    }
}
