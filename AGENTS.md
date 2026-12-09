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

- **Isolate 1 *new* peripheral per wiring change.** Never wire and power two untested peripheral circuits simultaneously for the first time. Verify each new peripheral independently before integrating it.
- **Unified breadboard verification (`bench-all-smoke`) & isolation fallback:** Screen #1 (`COM-OLED2.42`, Step 2) is live-verified on the 830-point breadboard, and the locked Step 3 (`PC7`/`PB1`/`PB2`) and Step 4 (`PC10`/`PC9`/`PC8`) controls are wired on the same breadboard with zero pin conflicts. Run the guided all-in-one `./scripts/flash_dabao.sh bench-all-smoke` wizard to verify Steps 3+4 sequentially on the unified breadboard, then proceed to Step 5 (`signet --hw-all`). Whenever wiring a circuit from scratch or isolating a hardware fault, fall back to the single-subsystem smoke tests (`buttons-piezo-smoke` with Step 4 disconnected, or `encoder-switch-smoke` with Step 3 disconnected) per the [Hardware Bring-Up Sequence](docs/HARDWARE_PINOUT.md#monday-bring-up).
- **Mentor Mode 3-bullet wiring check** before powering any newly wired breadboard circuit:
  1. **Power & voltage check:** Confirm 3.3V rail (`3V3`, Pin 36) and common `GND` — zero 5V (`VBUS`) on logic pins.
  2. **Signal & reserved-pin check:** Confirm each wire against `docs/HARDWARE_PINOUT.md` and verify `PB13`/`PB14`/`PC13` are untouched.
  3. **Pass/fail probe:** State the exact expected first observable signal (I2C scan address, BIO FIFO count, or GPIO transition) before applying power.

## 4. Engineering Quality & Scope Hygiene

- **Active stage gate (binding):** Obey the canonical [`ACTIVE STAGE GATE` and `OUT OF SCOPE UNTIL GATE PASSES`](docs/CONTEXT.md#active-stage-gate) in `docs/CONTEXT.md`. Until silicon verification of `bench-all-smoke` and `signet --hw-all` over USB-C passes, do not build or integrate Sprint 2 / parked scope (`ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`).
- No speculative infrastructure: no web frontend, no Docker stacks for the host proxy, no unused multi-chain abstractions.
- **Proof-gated changes & mandatory silicon evidence split:** Every behavior change must be proof-gated (`cargo test`, clippy/checks, or Verilator simulation) with exact pass/fail evidence. Every `docs/LAB_LOG.md` entry MUST explicitly separate **`COMPILED / SIMULATED`** evidence from **`LIVE ON SILICON`** evidence (and mark unrun hardware checks as pending) so host or `--build-only` passes are never conflated with silicon verification.
- **Frequent, small, descriptive local commits:** Create frequent, small local commits at each verified milestone or logical checkpoint with a clear verb/scope subject line after running the relevant checks; push to a remote only when explicitly requested.
- Update `docs/LAB_LOG.md` and `docs/CONTEXT.md` at the end of every lab or engineering session.

## 5. Git & SWE Hygiene

- **Branch lifecycle:** Keep unattended and overnight runs on short-lived feature branches until verified and approved by the user; once verified and approved (or for completed interactive tasks), merge cleanly into `master`, push `master` to `origin`, and delete merged local branches. Never `git push --force` to `master`.
- **Clean working tree & secret hygiene:** Never commit `.env`, raw private keys (`*.key`), `.db`/`.sqlite` audit files, `.venv/`, or built `.uf2` binaries (verify `.gitignore` before `git add`). Run `git status` after committing and always regenerate `HANDOFF.md` *after* the final commit on a clean `HEAD`.
- **No test weakening:** Never silence warnings with `#[allow(...)]` hacks, delete failing assertions, or loosen tolerance bounds to make CI green — fix the root cause or document a real blocker.
- **Locked reproducible builds:** Use `--locked` on `cargo test` and `cargo clippy` whenever dependencies should not change, and never add a crate without justifying why existing workspace crates are insufficient.
- **Small conventional commits:** Keep commits small, atomic, and conventional (`feat:`, `fix:`, `test:`, `docs:`, `chore:`) so any regression can be reverted cleanly.
- **Proof before "done":** Close every task with exact verification commands run and their observed exit codes — never "should work."
