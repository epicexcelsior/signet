# Signet Repository Rules (`AGENTS.md`)

These rules govern every coding, documentation, and hardware bring-up session in this repository.

## 1. Read Docs First & Ground All Embedded Code
- Read `docs/CONTEXT.md`, `docs/PROTOCOL.md`, `docs/HARDWARE_PINOUT.md`, and `docs/THREAT_MODEL.md` before changing code or pin assignments.
- **Zero guessed Xous, Baochip, or BIO APIs.** Verify every register, trait, IPC opcode, and slot offset against the cloned reference sources in `_refs/` (`xous-core`, `bio-sim`, `dabao`, `devcon8`) before writing or modifying embedded code.
- Keep one canonical source of truth. Update the relevant doc instead of duplicating pinouts, schemas, or policy numbers.

## 2. Dabao Hardware Safety (Non-Negotiable)
- **Strict 3.3V logic only.** Never apply 5V to any Dabao GPIO, SPI, I2C, or BIO pin. (`VBUS` / `VSYS` are power rails only.)
- **Reserved pins — never reassign:**
  - `PB13` (Pin 16 / BIO13 / UART2RX) and `PB14` (Pin 15 / BIO14 / UART2TX): `boot1` serial console at 1,000,000 baud 8N1.
  - `PC13` (Pin 1 / BIO29): Dabao USB SE0 switch & boot pin (`setup_usb_pins` / `setup_boot_pin` in `bao1x-hal`).
  - `PB11` (Pin 27 / BIO11 / I2C0SCL) and `PB12` (Pin 26 / BIO12 / I2C0SDA): I2C0 bus reserved for I2C peripherals.
  - `PB4` (Pin 34 / BIO4): Reserved per project pinout policy.
- **Flashing safety:** Always run `sync` and cleanly unmount the `BAOCHIP` USB mass-storage volume before pressing `PROG` (or `RESET`) on Linux. Prefer `./scripts/flash_dabao.sh <target>` (uses `cargo +1.100.1` and enforces `sync` + `udisksctl unmount` + `_refs/xous-core` cleanup). Never unplug during a `boot1` updater run.
- **Xous HAL startup race (mandatory):** Always call `signet_oled::wait_for_hal()` (blocking `XousNames::request_connection_blocking(SERVER_NAME_BAO1X_HAL)`) before `Hal::new()`, `IoxHal::new()`, or `Ssd1309::init()` in any detached Dabao app — upstream `Hal::new()` is non-blocking and panics with `ServerNotFound` if the app races ahead of PID 7 (`bao1x-hal-service`).
- **Screen #1 (`JOY-IT COM-OLED2.42`, SSD1309, 4-wire SPI) is LOCKED & LIVE-VERIFIED (2026-12-07; Step 2 PASSED)** on `SPI2` (`PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3V3`/`GND`) per `docs/HARDWARE_PINOUT.md`. Step 3 (`BTN_OK` `PC7`, `BTN_DENY` `PB1`, `PIEZO` `PB2`) and Step 4 (`ENC_A` `PC10`/`BIO26`, `ENC_B` `PC9`/`BIO25`, `KILL_SWITCH` `PC8`) are LOCKED pinouts (pending bench verification).
- See `.agents/skills/signet-dabao-bringup/SKILL.md` for verified Baochip-1x SPI2/BIO/Xous driver traps and flashing runbooks.

## 3. Lab Bring-Up & Mentor Mode
- **Isolate 1 peripheral per change.** Never wire or test two new peripherals (e.g., OLED + rotary encoder) in the same step. Verify each peripheral independently before integration.
- Bring up Screen #1 alone first; retain the verified OLED for live feedback during the isolated Step 3 and Step 4 tests. Keep Step 4 parts off-board during Step 3 and disconnect Step 3 controls during Step 4, then integrate all verified controls in Step 5. Follow the [bus-specific probe and image selection](docs/HARDWARE_PINOUT.md#monday-bring-up) in the pinout.
- **Mentor Mode 3-bullet wiring check** before powering any newly wired breadboard circuit:
  1. **Power & voltage check:** Confirm 3.3V rail (`3V3`, Pin 36) and common `GND` — zero 5V (`VBUS`) on logic pins.
  2. **Signal & reserved-pin check:** Confirm each wire against `docs/HARDWARE_PINOUT.md` and verify `PB13`/`PB14`/`PC13` are untouched.
  3. **Pass/fail probe:** State the exact expected first observable signal (I2C scan address, BIO FIFO count, or GPIO transition) before applying power.

## 4. Engineering Quality & Scope Hygiene
- No speculative infrastructure: no web frontend, no Docker stacks for the host proxy, no unused multi-chain abstractions.
- Every behavior change must be proof-gated: run `cargo test`, clippy/checks, or Verilator simulation and record exact pass/fail evidence.
- Update `docs/LAB_LOG.md` and `docs/CONTEXT.md` at the end of every lab or engineering session.
