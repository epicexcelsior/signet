# Signet Hardware Pinout & Lab Bill of Materials

> **SAFETY WARNING:** The CrossBar Dabao (`Baochip-1x`) is a **strictly 3.3V** logic board. **NEVER connect 5V (`VBUS` Pin 40) to any GPIO, SPI, I2C, or BIO pin.** Power all peripherals from `3V3` (Pin 36) with shared `GND`. Always **unplug USB-C before changing any breadboard wires**.

Header numbers, BIO indices, and available alternate functions are verified against `_refs/dabao/docs/pinout/pins.csv`. Reserved USB/boot, UART2, and I2C0 assignments are cross-checked against `_refs/xous-core/libs/bao1x-hal/src/board/dabao.rs`; the OLED SPI2 configuration matches `_refs/xous-core/libs/bao1x-hal/src/board/baosec.rs` (`setup_display_pins` for `SpimChannel::Channel2`).
CAD STEP files in `_refs/dabao/`: `baochip0-es.STEP` and `dabao_v3c_step.zip`.

## Hardware Reference Photos & Wiring Diagrams
- Annotated Step 2 wiring diagram (Screen #1 OLED — **PASSED, live on silicon**): [step2-oled-spi-wiring.png](hardware_photos/step2-oled-spi-wiring.png)
- Annotated Step 3 wiring diagram (OK/DENY buttons + piezo): [step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png)
- Annotated Step 4 wiring diagram (ALPS encoder on BIO Core 0 + red stop-switch): [step4-encoder-killswitch-wiring.png](hardware_photos/step4-encoder-killswitch-wiring.png)
- Confirmed Screen #1 backplate (`JOY-IT COM-OLED2.42`, `R19(0)` + `R21(0)` populated -> 4-wire SPI): [com-oled2.42-backplate.jpg](hardware_photos/com-oled2.42-backplate.jpg)
- CrossBar Dabao top view (`HMV91R`, Stepping `A0`): [dabao-board-top.jpg](hardware_photos/dabao-board-top.jpg)

## 1. Confirmed & Owned Lab Parts

| Component | Status | Notes |
|---|---|---|
| **CrossBar Dabao (`dabao_v3c`, SN `HMV91R`)** | **VERIFIED LIVE (Steps 1–5, through 2026-12-09)** | Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`; USB boot/console and integrated `signet --hw-all` verified over `/dev/ttyACM0`. Soldered 2.54 mm headers support the verified unified breadboard circuit. |
| **2.42" OLED (`JOY-IT COM-OLED2.42`, SSD1309)** | **LIVE-VERIFIED PASS (2026-12-07)** | Backplate verified (`OEL1M0268FPC-C1-E`): `R19(0)` (`102`) + `R21(0)` (`102`) populated -> `BS1=0, BS2=0` = **4-wire SPI**. 3.3V native. Soldered, wired, and verified live with `dabao-app/oled-smoke` animated splash + wave. |
| **ALPS Rotary Encoder** | **LOCKED: `ENC_A` `PC10`/`BIO26`, `ENC_B` `PC9`/`BIO25`** | Confirmed 360-deg mechanical quadrature encoder; center common to `GND`. Decoded on BIO Core 0 (`bio/quad_encoder/`); CW/CCW detents PASSED LIVE ON SILICON in unified `bench-all-smoke` (2026-12-09). Optional push switch (`SW`) unused. |
| **1.8" TFT (`RB-TFT1.8-T`)** | Sprint 2 parked | **OUT OF SCOPE for Sprint 1.** Held in reserve while Screen #1 (`COM-OLED2.42`) is locked. |
| **Red-cap stop toggle switch** | **LOCKED: `KILL_SWITCH` `PC8`** | Active-low input with internal pull-up + Schmitt trigger. Closed to `GND` = `ARMED`; open/unwired = `KILL_SWITCH` (fail-closed). `bench-all-smoke` transitions PASSED LIVE ON SILICON (2026-12-09); mid-prompt override on `signet --hw-all` remains pending. |
| **3-position toggle switch** | Sprint 2 parked | **OUT OF SCOPE for Sprint 1.** Reserved for Sprint 2 mode/profile selector. |
| **12×12 mm tactile buttons** | **LOCKED: `BTN_OK` `PC7`, `BTN_DENY` `PB1`** | Active-low inputs with internal pull-ups + Schmitt triggers; other legs to `GND`. `OK`, `OK HOLD`, and `DENY` PASSED LIVE ON SILICON in unified `bench-all-smoke` (2026-12-09). |
| **Piezo buzzer** | **LOCKED: `PIEZO` `PB2` / `PWM1.2`** | Passive piezo `+` to 3.3V GPIO/PWM-capable output with 2 mA drive, `−` to `GND`. Confirm/danger chimes PASSED LIVE ON SILICON in unified `bench-all-smoke` (2026-12-09). |
| **LEDs & current-limiting resistors** | Owned (Sprint 2 optional) | Armed/status visual indicators (`3.3V` safe resistor values: `220Ω–330Ω`); spare pin `PB5` reserved. |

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
| 4 | `PC11` | `BIO27` | `QSPI1CLK` | — | **SPARE** (Reserved: Sprint 2 ESP32-C6 bridge) |
| 5 | `PC10` | `BIO26` | `QSPI1D3` | — | **LOCKED (Step 4: `ENC_A`, ALPS outer pin A)** |
| 6 | `PC9` | `BIO25` | `QSPI1D2` | `ADC0` | **LOCKED (Step 4: `ENC_B`, ALPS outer pin B)** |
| 7 | `PC8` | `BIO24` | `QSPI1D1` | — | **LOCKED (Step 4: `KILL_SWITCH`, red toggle)** |
| 9 | `PC7` | `BIO23` | `QSPI1D0` | — | **LOCKED (Step 3: `BTN_OK`, tactile button)** |
| 29 | `PB1` | `BIO1` | — | `PWM1.1` | **LOCKED (Step 3: `BTN_DENY`, tactile button)** |
| 31 | `PB2` | `BIO2` | — | `PWM1.2` | **LOCKED (Step 3: `PIEZO`, buzzer output)** |
| 32 | `PB3` | `BIO3` | — | `PWM1.3` | **SPARE** (Reserved: Sprint 2 ESP32-C6 bridge) |
| 35 | `PB5` | `BIO5` | — | — | **SPARE** (Reserved: optional status LED / Push-to-Talk `PTT`; `dabao-console` default WS2812 demo pin) |

## 5. Locked Step 3 Wiring Table (`BTN_OK`, `BTN_DENY`, `PIEZO`)

**Pinout LOCKED (2026-12-08); PASSED LIVE ON SILICON (2026-12-09) on the unified 830-point breadboard via `bench-all-smoke`.** Keep the live-verified Step 2 OLED connected using its unchanged [SPI2 wiring](#2-locked-screen-1-wiring-table-joy-it-com-oled242-4-wire-spi). Because Steps 2–4 have zero pin conflicts, use `./scripts/flash_dabao.sh bench-all-smoke` to recheck these controls on the unified breadboard; when wiring Step 3 from scratch or isolating a fault, keep Step 4 parts off-board and flash `buttons-piezo-smoke`. Unplug USB-C before changing any wires.

| Signal | Dabao Pin / Header # / BIO | Mode | Peripheral Connection / Ground Return |
|---|---|---|---|
| `BTN_OK` | `PC7` / Pin 9 / `BIO23` | Active-low GPIO input; internal pull-up + Schmitt trigger | One button leg to `PC7`; other leg to `GND` Pin 8 or the common breadboard GND rail. |
| `BTN_DENY` | `PB1` / Pin 29 / `BIO1` | Active-low GPIO input; internal pull-up + Schmitt trigger | One button leg to `PB1`; other leg to `GND` Pin 28 or the common breadboard GND rail. |
| `PIEZO` | `PB2` / Pin 31 / `BIO2` / `PWM1.2` | 3.3V GPIO/PWM-capable output; 2 mA drive | Piezo `+` to `PB2`; piezo `−` to `GND` Pin 33 or the common breadboard GND rail. |

### Mentor Mode 3-Bullet Pre-Power Check — Step 3

- **Power & voltage:** Confirm `3V3` Pin 36 and a common GND rail with the OLED; use only 3.3V logic, with no `VBUS`/5V on any signal.
- **Signals & reserved pins:** Check `PC7` Pin 9, `PB1` Pin 29, `PB2` Pin 31 and their ground returns against the table; preserve every OLED wire and leave all [reserved pins](#3-reserved-dabao-pins-do-not-reassign) untouched. (If running the isolated `buttons-piezo-smoke` fallback, keep Step 4 parts off-board.)
- **Pass/fail probe:** With `bench-all-smoke` (or isolated `buttons-piezo-smoke`), first expect OLED `READY` / checklist prompt with both buttons released (`HIGH`). Pressing OK or DENY pulls its input `LOW`, shows the live `OK`/`DENY` event, and plays the confirm/danger piezo chime. Confirm matching events with `python3 scripts/serial_peek.py --seconds 45` (`--seconds 10` for isolated smoke); hold OK for more than 800 ms to check `OK HOLD`.

## 6. Locked Step 4 Wiring Table (`ENC_A`, `ENC_B`, `ENC_C`, `KILL_SWITCH`)

**Pinout LOCKED (2026-12-08); PASSED LIVE ON SILICON (2026-12-09) on the unified 830-point breadboard via `bench-all-smoke`.** Keep the live-verified Step 2 OLED connected for on-board feedback. On the unified 830-point breadboard, recheck these signals via `./scripts/flash_dabao.sh bench-all-smoke`; when wiring Step 4 from scratch or isolating a Step 4 fault, disconnect the Step 3 buttons and piezo and flash `encoder-switch-smoke`. Unplug USB-C before changing any wires. Physical mid-prompt `PC8` override on the integrated `signet --hw-all` image remains **PENDING ON SILICON**.

| Signal | Dabao Pin / Header # / BIO | Mode | Peripheral Connection / Ground Return |
|---|---|---|---|
| `ENC_A` | `PC10` / Pin 5 / `BIO26` | BIO-capable input; internal pull-up + Schmitt trigger | ALPS outer pin A to `PC10`. |
| `ENC_B` | `PC9` / Pin 6 / `BIO25` | BIO-capable input; internal pull-up + Schmitt trigger | ALPS outer pin B to `PC9`. |
| `ENC_C` | `GND` / Pin 3 | Center common ground | ALPS center common to `GND` Pin 3 or the common breadboard GND rail. |
| `KILL_SWITCH` | `PC8` / Pin 7 / `BIO24` | Active-low GPIO input; internal pull-up + Schmitt trigger | One red toggle leg to `PC8`; other leg to `GND` Pin 8 or the common breadboard GND rail. Closed to GND (`LOW`) = `ARMED`; open/unwired (`HIGH`) = `KILL_SWITCH` (fail-closed). |

### Mentor Mode 3-Bullet Pre-Power Check — Step 4

- **Power & voltage:** Confirm `3V3` Pin 36 and common ground with the OLED and encoder common; use only 3.3V logic, with no `VBUS`/5V on any signal.
- **Signals & reserved pins:** Check `PC10` Pin 5 / `BIO26`, `PC9` Pin 6 / `BIO25`, `PC8` Pin 7 / `BIO24`, and GND Pins 3/8; preserve every OLED wire and leave all [reserved pins](#3-reserved-dabao-pins-do-not-reassign) untouched. (If running the isolated `encoder-switch-smoke` fallback, keep Step 3 controls off-board.)
- **Pass/fail probe:** With `bench-all-smoke` (or isolated `encoder-switch-smoke`), an open/unwired toggle must show the OLED `KILL_SWITCH` lock. Close it to GND for `ARMED`, turn the encoder to see live BIO `+1`/`−1` scrolling, then open the toggle to check the instant `KILL_SWITCH` lock. Confirm `CW pos=…`/`CCW pos=…` and switch transitions with `python3 scripts/serial_peek.py --seconds 45` (`--seconds 10` for isolated smoke).

## Owned Hardware Inventory & Pin Reserve (Sprint 2 Parked)

### Dabao Signal Pin Budget (Verified Against Section 4 & `_refs/dabao/docs/pinout/pins.csv`)

- **11 / 14 allocatable signal pins LOCKED for Sprint 1:**
  - **OLED SPI2 (5 pins):** `PC0` (Pin 14 / `BIO16`), `PC1` (Pin 12 / `BIO17`), `PC2` (Pin 11 / `BIO18`), `PC3` (Pin 10 / `BIO19`), `PC12` (Pin 2 / `BIO28`).
  - **Step 3 buttons & piezo (3 pins):** `PC7` (Pin 9 / `BIO23`), `PB1` (Pin 29 / `BIO1`), `PB2` (Pin 31 / `BIO2`).
  - **Step 4 BIO encoder & kill-switch (3 pins):** `PC10` (Pin 5 / `BIO26`), `PC9` (Pin 6 / `BIO25`), `PC8` (Pin 7 / `BIO24`).
- **3 / 14 spare signal pins (unwired in Sprint 1):**
  - `PC11` (Pin 4 / `BIO27`) and `PB3` (Pin 32 / `BIO3`) — **reserved for the Sprint 2 ESP32-C6 bridge** (alternative: reserved hardware `I2C0` on `PB11` Pin 27 / `PB12` Pin 26).
  - `PB5` (Pin 35 / `BIO5`) — **reserved for optional status LED / Push-to-Talk (`PTT`)**.
- **Reserved `I2C0` bus (untouched in Sprint 1):** `PB11` (Pin 27 / `BIO11` / `I2C0SCL`) and `PB12` (Pin 26 / `BIO12` / `I2C0SDA`), held available for Sprint 2 I2C peripherals or an I2C-based ESP32-C6 bridge.

### Parked Owned Hardware — OUT OF SCOPE for Sprint 1

All items below are owned and remain parked until after Berlin / CrossBar submission. The Sprint 1 [Active Stage Gate](CONTEXT.md#active-stage-gate) passed on silicon on 2026-12-09; this does not bring Sprint 2 integration into the current scope. `OpenSK FIDO2`, `CAD/enclosure`, and `Path B GPIO-HIL` also remain parked.

| Owned Hardware | Sprint 1 Status | Sprint 2 Planned Role / Pin Reserve |
|---|---|---|
| **3-position toggle switch** | **OUT OF SCOPE for Sprint 1 (Sprint 2 parked)** | Mode / profile selector (unassigned in Sprint 1). |
| **1.8" TFT (`RB-TFT1.8-T`)** | **OUT OF SCOPE for Sprint 1 (Sprint 2 parked)** | Backup display; Screen #1 (`JOY-IT COM-OLED2.42`) is locked. |
| **ESP32-C6 Super Mini** | **OUT OF SCOPE for Sprint 1 (Sprint 2 parked)** | Untethered BLE/Wi-Fi bridge; `PC11`/`PB3` (or `I2C0` `PB11`/`PB12`) reserved. |
| **Seeker Android phone** | **OUT OF SCOPE for Sprint 1 (Sprint 2 parked)** | Mobile companion / untethered approval client over Sprint 2 bridge. |
| **Solana badge** | **OUT OF SCOPE for Sprint 1 (Sprint 2 parked)** | Post-gate integration / showcase hardware. |

<a id="monday-bring-up"></a>
## Hardware Bring-Up Sequence (Steps 1–5)

Before powering any newly wired circuit, complete the Mentor Mode 3-bullet check in [AGENTS.md](../AGENTS.md#3-lab-bring-up--mentor-mode): confirm 3.3V and common ground, verify signals and reserved pins, and name the first pass/fail probe. Use `./scripts/flash_dabao.sh <target>` (it runs `sync` and cleanly unmounts `BAOCHIP` before prompting you to press `PROG`).

1. **Step 1 — Bare Dabao USB check (`LIVE ON SILICON` PASS 2026-12-07):** Confirmed `HMV91R` (`boot1 v0.10.0-61-g5397e1b48`) mounts `BAOCHIP`, boots factory Xous `dabao-console`, and answers over `/dev/ttyACM0`.
2. **Step 2 — Screen #1 (`COM-OLED2.42`, 4-wire SPI — `LIVE ON SILICON` PASS 2026-12-07 isolated & 2026-12-08 unified 830-pt breadboard):** Soldered 2.54 mm headers, wired the 7 SPI2 lines per [step2-oled-spi-wiring.png](hardware_photos/step2-oled-spi-wiring.png), flashed `oled-smoke` (`loader.uf2` + `xous.uf2` + `apps.uf2`), and verified the animated yellow `SIGNET` splash + ~14 FPS wave live on silicon. *(Subsequent flashes only need `apps.uf2`.)*
3. **Steps 3 & 4 — Unified 830-point breadboard controls (`bench-all-smoke` — `LIVE ON SILICON` PASS 2026-12-09):** The unified breadboard passed `OK`, `OK HOLD`, `DENY`, confirm/danger piezo chimes, red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 CW/CCW detents. To repeat the smoke check with Steps 2–4 wired (zero pin conflicts per [step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png) and [step4-encoder-killswitch-wiring.png](hardware_photos/step4-encoder-killswitch-wiring.png)), run `./scripts/flash_dabao.sh bench-all-smoke`, press `PROG` after unmount, and follow the guided OLED checklist with `python3 scripts/serial_peek.py --seconds 45`.
   - *Single-peripheral isolation fallback:* When wiring a new peripheral from scratch or isolating a channel fault, keep the other group off-board and flash `./scripts/flash_dabao.sh buttons-piezo-smoke` (Step 3 only: `PC7`/`PB1`/`PB2`) or `./scripts/flash_dabao.sh encoder-switch-smoke` (Step 4 only: `PC10`/`PC9`/`PC8`) with `python3 scripts/serial_peek.py --seconds 10`.
4. **Step 5 — Full USB-C integration (`signet --hw-all` — `LIVE ON SILICON` PASS 2026-12-09):** With verified Steps 2–4 connected, `signet-proxy ping --usb /dev/ttyACM0` and `./scripts/berlin_demo.sh --usb /dev/ttyACM0` passed: `git push --force origin main` T3 DENY (remote SHA unchanged), `/api/quote` `$0.05` T0 ALLOW with a 65-byte EIP-3009 signature and OWC slot `128` `0 → 5` ticks, `/api/trap` `$45.00` T3 DENY, and all 3 signed receipts verified plus 1-byte tamper rejected. [Lab evidence](LAB_LOG.md), [Live Claude hook template](claude-settings.usb.example.json)

**`PENDING ON SILICON`:** Transfer the circuit to perfboard and run post-solder USB checks per [PERFBOARD_GUIDE.md](PERFBOARD_GUIDE.md); physically verify `PC8` mid-prompt override on `signet --hw-all`. Use simulator rehearsals to preserve the `95` remaining autonomous OWC ticks (`19` more `$0.05` runs) on `HMV91R` slot `128`. Upstream keystore caller ACLs and developer-mode/side-channel limitations remain unresolved. [OWC budget](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules), [Threat model](THREAT_MODEL.md)
