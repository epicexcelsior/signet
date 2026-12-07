# Signet Hardware Pinout & Lab Bill of Materials

> **SAFETY WARNING:** The CrossBar Dabao (`Baochip-1x`) is a **strictly 3.3V** logic board. **NEVER connect 5V (`VBUS` Pin 40) to any GPIO, SPI, I2C, or BIO pin.** Power all peripherals from `3V3` (Pin 36) with shared `GND`. Always **unplug USB-C before changing any breadboard wires**.

Ground-truth Dabao header mapping verified from `_refs/dabao/docs/pinout/pins.csv`, `_refs/xous-core/libs/bao1x-hal/src/board/dabao.rs`, and `_refs/xous-core/libs/bao1x-hal/src/board/baosec.rs` (`setup_display_pins` for `SpimChannel::Channel2`).
CAD STEP files in `_refs/dabao/`: `baochip0-es.STEP` and `dabao_v3c_step.zip`.

## Hardware Reference Photos & Wiring Diagrams
- Annotated Step 2 wiring diagram (Screen #1 OLED — **DONE**): [step2-oled-spi-wiring.png](hardware_photos/step2-oled-spi-wiring.png)
- Annotated Step 3 wiring diagram (OK/DENY buttons + piezo): [step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png)
- Annotated Step 4 wiring diagram (ALPS encoder on BIO Core 0 + red stop-switch): [step4-encoder-switch-wiring.png](hardware_photos/step4-encoder-switch-wiring.png)
- Confirmed Screen #1 backplate (`JOY-IT COM-OLED2.42`, `R19(0)` + `R21(0)` populated -> 4-wire SPI): [com-oled2.42-backplate.jpg](hardware_photos/com-oled2.42-backplate.jpg)
- CrossBar Dabao top view (`HMV91R`, Stepping `A0`): [dabao-board-top.jpg](hardware_photos/dabao-board-top.jpg)

## 1. Confirmed & Owned Lab Parts

| Component | Status | Notes |
|---|---|---|
| **CrossBar Dabao (`dabao_v3c`, SN `HMV91R`)** | **VERIFIED LIVE (2026-12-07)** | Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`, factory Xous `dabao-console` verified over `/dev/ttyACM0`. Bare header pads — solder 2.54 mm pin headers before breadboard wiring. |
| **2.42" OLED (`JOY-IT COM-OLED2.42`, SSD1309)** | **LIVE-VERIFIED PASS (2026-12-07)** | Backplate verified (`OEL1M0268FPC-C1-E`): `R19(0)` (`102`) + `R21(0)` (`102`) populated -> `BS1=0, BS2=0` = **4-wire SPI**. 3.3V native. Soldered, wired, and verified live with `dabao-app/oled-smoke` animated splash + wave. |
| **ALPS Rotary Encoder** | **CONFIRMED 360-deg mechanical quadrature encoder** | 2-bit Gray-code quadrature (`A`, `B`) + optional push switch (`SW`). Decoded on BIO Core 0 (`bio/quad_encoder/`). |
| **1.8" TFT (`RB-TFT1.8-T`)** | Backup / Secondary | Held in reserve while bringing up Screen #1 (`COM-OLED2.42`). |
| **Red-cap stop toggle switch** | Owned | Planned `ARMED` / `KILL_SWITCH` interlock. GPIO assignment and active-low pull-up behavior pending isolated bench verification (target: disarmed on open/unwired). |
| **3-position toggle switch** | Owned | Mode / profile selector (Sprint 1 stretch / Sprint 2). |
| **12×12 mm tactile buttons** | Owned | `OK` and `DENY` (+ optional `VOICE_STEER`) physical buttons. |
| **Piezo buzzer** | Owned | Tactile audio feedback for T2/T3 friction & kill-switch alert (PWM-capable BIO/GPIO). |
| **LEDs & current-limiting resistors** | Owned | Armed/status visual indicators (`3.3V` safe resistor values: `220Ω–330Ω`). |

## 2. Locked Screen #1 Wiring Table (`JOY-IT COM-OLED2.42`, 4-Wire SPI)

Matches Baochip's reference SPI2 mapping (`bao1x-hal::board::baosec::setup_display_pins`, `SpimChannel::Channel2`, `IoxPort::PC`, `IoxFunction::AF2` on CLK/MOSI/CS and `IoxFunction::Gpio` on DC/RST):

| Wire # | Suggested Color | Dabao Pin (Silkscreen) | Dabao Header # | Dabao Function | OLED Pin # | OLED Label | Notes |
|---:|---|---|---:|---|---:|---|---|
| **1** | Black | `GND` | Pin 13 (bottom row) | Ground | **Pin 1** | `VSS` | Connect ground FIRST |
| **2** | Red | `3.3V` | Pin 36 (top row) | 3.3V Rail | **Pin 2** | `VDD` | **NEVER connect to `VBUS` (5V)!** |
| **3** | Yellow | `PC0` | Pin 14 (bottom row) | `SPI2CLK` (`AF2`) | **Pin 7** | `D0` | SPI Clock (`SCLK`) |
| **4** | Blue | `PC1` | Pin 12 (bottom row) | `SPI2D0` (`AF2`) | **Pin 8** | `D1` | SPI Data (`SDIN` / `MOSI`) |
| **5** | Green | `PC2` | Pin 11 (bottom row) | GPIO Output | **Pin 4** | `A0` | Data/Command (`DC`: High=Data, Low=Cmd) |
| **6** | Orange | `PC3` | Pin 10 (bottom row) | `SPI2CS0` (`AF2`) | **Pin 15** | `CS` | Chip Select (active-low) |
| **7** | White | `PC12` | Pin 2 (bottom row) | GPIO Output | **Pin 16** | `RST` | Hardware Reset (active-low) |

- **Leave ALL other OLED pins unconnected:** Pin 3 (`V0`), Pin 5 (`WR`), Pin 6 (`RD`), Pins 9–14 (`D2`–`D7`), Pins 17–18 (`BS1`), Pin 19 (`NC`), Pin 20 (`FG`).

## 3. Reserved Dabao Pins (DO NOT REASSIGN)

| Header Index | Pin Name | BIO | Function | Why Reserved |
|---:|---|---|---|---|
| 1 | `PC13` | `BIO29` | USB SE0 / Boot | Driven by `boot1` and `bao1x-hal::board::dabao::setup_usb_pins` / `setup_boot_pin`. |
| 15 | `PB14` | `BIO14` | `UART2TX` | `boot1` & kernel serial console TX (1,000,000 baud 8N1). |
| 16 | `PB13` | `BIO13` | `UART2RX` | `boot1` & kernel serial console RX (1,000,000 baud 8N1). |
| 26 | `PB12` | `BIO12` | `I2C0SDA` | Reserved for hardware I2C0 (`bao1x_api::I2cChannel::Channel0`). |
| 27 | `PB11` | `BIO11` | `I2C0SCL` | Reserved for hardware I2C0 (`bao1x_api::I2cChannel::Channel0`). |
| 34 | `PB4` | `BIO4` | Reserved | Locked per project pinout policy (do not allocate). |
| 30 | `RUN` | — | `RST_N` | SoC hardware reset. |
| 36–40 | `3V3`, `ON`, `GND`, `VSYS`, `VBUS` | — | Power rails | Power/enable only (`3V3` = 3.3V logic supply; `VBUS` = 5V DO NOT USE for logic). |

## 4. Full Dabao Signal Pin Allocation (From `_refs/dabao/docs/pinout/pins.csv`)

| Header Index | Pin Name | BIO | SPI / QSPI | I2C / PWM / ADC | Signet Assignment |
|---:|---|---|---|---|---|
| 14 | `PC0` | `BIO16` | `SPI2CLK` | `PWM2.0` | **LOCKED: Screen #1 OLED `D0` (SCLK)** |
| 12 | `PC1` | `BIO17` | `SPI2D0` | `PWM2.1` | **LOCKED: Screen #1 OLED `D1` (MOSI)** |
| 11 | `PC2` | `BIO18` | `SPI2D1` | `PWM2.2` | **LOCKED: Screen #1 OLED `A0` (DC)** |
| 10 | `PC3` | `BIO19` | `SPI2CS0` | `PWM2.3` | **LOCKED: Screen #1 OLED `CS`** |
| 2 | `PC12` | `BIO28` | `QSPI1CS0` | — | **LOCKED: Screen #1 OLED `RST`** |
| 4 | `PC11` | `BIO27` | `QSPI1CLK` | — | **TBD** (Spare GPIO) |
| 5 | `PC10` | `BIO26` | `QSPI1D3` | — | **TBD** (Candidate: ALPS Encoder A — BIO26) |
| 6 | `PC9` | `BIO25` | `QSPI1D2` | `ADC0` | **TBD** (Candidate: ALPS Encoder B — BIO25) |
| 7 | `PC8` | `BIO24` | `QSPI1D1` | — | **TBD** (Candidate: Red-cap Stop Switch) |
| 9 | `PC7` | `BIO23` | `QSPI1D0` | — | **TBD** (Candidate: `OK` tactile button) |
| 29 | `PB1` | `BIO1` | — | `PWM1.1` | **TBD** (Candidate: `DENY` tactile button) |
| 31 | `PB2` | `BIO2` | — | `PWM1.2` | **TBD** (Candidate: Piezo buzzer PWM) |
| 32 | `PB3` | `BIO3` | — | `PWM1.3` | **TBD** (Candidate: Status LED / Voice-Steer button) |
| 35 | `PB5` | `BIO5` | — | — | **TBD** (Note: `dabao-console` default WS2812 demo pin) |

<a id="monday-bring-up"></a>
## Hardware Bring-Up Sequence (Steps 1–5)

Before powering each newly wired circuit, complete the Mentor Mode 3-bullet check in [AGENTS.md](../AGENTS.md#3-lab-bring-up--mentor-mode): confirm 3.3V and common ground, verify signals and reserved pins, and name the first pass/fail probe. Use `./scripts/flash_dabao.sh <target>` (it runs `sync` and cleanly unmounts `BAOCHIP` before prompting you to press `PROG`).

1. **Step 1 — Bare Dabao USB check (DONE 2026-12-07):** Confirmed `HMV91R` (`boot1 v0.10.0-61-g5397e1b48`) mounts `BAOCHIP`, boots factory Xous `dabao-console`, and answers over `/dev/ttyACM0`.
2. **Step 2 — Screen #1 alone (`COM-OLED2.42`, 4-wire SPI — DONE 2026-12-07):** Soldered 2.54 mm headers, wired the 7 SPI2 lines per [step2-oled-spi-wiring.png](hardware_photos/step2-oled-spi-wiring.png), flashed `oled-smoke` (`loader.uf2` + `xous.uf2` + `apps.uf2`), and verified the animated yellow `SIGNET` splash + ~14 FPS wave live on silicon. *(Subsequent flashes only need `apps.uf2`.)*
3. **Step 3 — OK/DENY buttons + piezo isolated (Tue AM):** Wire the 6 button/piezo lines per [step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png) (`OK` on `PC7` + `GND`, `DENY` on `PB1` + `GND`, passive piezo on `PB2` + `GND`), keep Step 4 parts off-board, flash `./scripts/flash_dabao.sh buttons-piezo-smoke`, press `PROG`, and confirm `OK`/`OK HOLD`/`DENY` events + 2 kHz / 800 Hz chirps via `python3 scripts/serial_peek.py --seconds 10`.
4. **Step 4 — ALPS encoder (BIO Core 0) + red stop-switch isolated (Tue PM):** Wire the 5 lines per [step4-encoder-switch-wiring.png](hardware_photos/step4-encoder-switch-wiring.png) (`ENC C` `GND` Pin 3, `ENC A` `PC10`/`BIO26`, `ENC B` `PC9`/`BIO25`, `STOP-SW` `PC8` <-> `GND` Pin 8), flash `./scripts/flash_dabao.sh encoder-switch-smoke`, press `PROG`, and confirm `CW pos=...`/`CCW pos=...` detents and `ARMED`/`KILL_SWITCH` transitions over `/dev/ttyACM0`.
5. **Step 5 — Full integration (Wed):** Reconnect all verified peripherals (zero pin conflicts across Steps 2–4), flash `./scripts/flash_dabao.sh signet --hw-all`, verify `signet-proxy ping --usb /dev/ttyACM0`, and run end-to-end Claude Code `PreToolUse` + `$45` x402 trap approvals with `signet-proxy verify-log`.
