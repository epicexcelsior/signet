# Signet — Project Context & Live Status

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal, and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS).

## Dual-Sprint Goals & Deadlines

| Sprint | Milestone | Target Date | Scope |
|---|---|---|---|
| **Sprint 1** | Pre-Berlin Freeze | Thu Dec 10, 2026 | Dabao breadboard prototype with a display, ALPS encoder on BIO Core 0, physical stop switch, OK/DENY buttons, Claude Code `PreToolUse` hook, and hostile `x402` demo. |
| **Sprint 1** | CrossBar Dabao Hackathon Submission | Tue Dec 15, 2026, 21:00 ET | Demo video, reproducible build, audited protocol and threat model, tamper-evident audit log, and BIO RTL and Xous process-boundary evidence. |
| **Sprint 2** | LMU SWH Final Deliverable | Sun Jan 17, 2027 | Enclosure/CAD integration, ESP32-C6 Rust BLE bridge for untethered approval, and OpenSK FIDO2 storage shim evaluation from `apps-baosec`. |

## Active Stage Gate

- **`ACTIVE STAGE GATE` (Sprint 1):** Silicon verification on the unified 830-point breadboard of:
  1. `bench-all-smoke` (Steps 3+4: `OK`, `OK HOLD`, `DENY`, piezo confirm/danger chimes, fail-closed `PC8` `KILL_SWITCH`/`ARMED`, and BIO Core 0 `ENC_A`/`ENC_B` CW/CCW detents), and
  2. `signet --hw-all` over USB-C (Step 5: live `signet-proxy ping --usb /dev/ttyACM0`, `hook-claude --usb`, `demo-x402 --usb`, and `verify-log` including a 1-byte tamper negative check).
- **`OUT OF SCOPE UNTIL GATE PASSES` (Sprint 2 / Parked):** `ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, and `Path B GPIO-HIL`. See [Owned Hardware Inventory & Pin Reserve](HARDWARE_PINOUT.md#owned-hardware-inventory--pin-reserve-sprint-2-parked).

## Live Status (2026-12-09 — Full 830-pt Breadboard OLED Verified + HAL Startup Race Fixed)

- **`LIVE ON SILICON` (verified on physical Dabao):**
  - **Step 1 PASS:** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) verified live over USB-C.
  - **Step 2 PASSED (2026-12-07 isolated & 2026-12-08 unified breadboard):** 2.42" yellow **JOY-IT `COM-OLED2.42`** (SSD1309, 4-wire SPI2 on `PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`) verified live on both the isolated setup and the full 830-point breadboard (`SIGNET OLED-SMOKE: SSD1309 SPI2 LIVE` over `/dev/ttyACM0`; `loader.uf2` + `xous.uf2` + `apps.uf2` matched).
- **`PENDING ON SILICON` (wired on breadboard, awaiting HAL-race-fixed flash):**
  - **Steps 3–4 pinouts LOCKED (2026-12-08):** `BTN_OK` `PC7`, `BTN_DENY` `PB1`, `PIEZO` `PB2`; `ENC_A` `PC10`/`BIO26`, `ENC_B` `PC9`/`BIO25`, `KILL_SWITCH` `PC8`. Cross-checked against `_refs/dabao` pin CSV and `_refs/xous-core` HAL reservations with zero OLED/reserved-pin conflicts. [Canonical wiring tables](HARDWARE_PINOUT.md#5-locked-step-3-wiring-table-btn_ok-btn_deny-piezo)
  - **Step 5 USB-C integration:** Live `/dev/ttyACM0` `signet --hw-all` approval & `verify-log` tamper check.
- **`COMPILED / SIMULATED` (host, RTL, and `--build-only` firmware):**
  - **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
  - **Protocol (`crates/signet-proto`):** `#![no_std]` + `alloc`; passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](PROTOCOL.md)
  - **Host proxy (`crates/host-proxy`):** Passes **37 workspace tests** (`1` host unit + `24` host integration including `9` Linux PTY USB-CDC loopback tests + `12` protocol), `clippy -D warnings`, and `rustfmt`. Real Unix/Linux `UsbSerialTransport` (`termios` + `poll` + 3s heartbeat) wired into `signet-proxy ping --usb`, `hook-claude --usb`, and `demo-x402 --usb`. [Lab log](LAB_LOG.md)
  - **BIO (`bio/quad_encoder/`):** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation proof](bio_sim_proof.txt)
  - **Xous Dabao firmware (`dabao-app/`):** Shared `signet-oled` SPI2 driver + `wait_for_hal()` blocking startup barrier (fixes upstream `Hal::new()` non-blocking `ServerNotFound` boot race caught by Codex `gpt-6.1-sol` audit), OLED-enabled `buttons-piezo-smoke` (Step 3), `encoder-switch-smoke` (Step 4), guided all-in-one `bench-all-smoke` (Steps 3+4), and `signet-vault` (`hw-oled` & `hw-controls`). All 5 UF2 targets compile with 0 Signet warnings via `./scripts/flash_dabao.sh <target> --build-only`. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](THREAT_MODEL.md#trust-boundaries)
  - **Bench tooling & runbooks:** Safe flasher [flash_dabao.sh](../scripts/flash_dabao.sh), serial reader [serial_peek.py](../scripts/serial_peek.py), live-USB Claude hook template [claude-settings.usb.example.json](claude-settings.usb.example.json), regenerated 4200×3100 annotated wiring guides in [hardware_photos/](hardware_photos/) (`step2-oled-spi-wiring.png`, `step3-buttons-piezo-wiring.png`, `step4-encoder-killswitch-wiring.png`), and updated runbook [.agents/skills/signet-dabao-bringup/SKILL.md](../.agents/skills/signet-dabao-bringup/SKILL.md).

## Locked Pre-Berlin Sprint Order (Before Thu Dec 10 AM)

- **Step 2 (PASSED — `LIVE ON SILICON` 2026-12-07 & 2026-12-08):** OLED SPI2 animated splash + wave (`COM-OLED2.42` + `dabao-app/oled-smoke`) confirmed live on the full 830-point breadboard.
- **Steps 3 & 4 (LOCKED PINOUT, WIRED ON UNIFIED BREADBOARD — READY FOR HAL-FIXED FLASH):** Run the guided all-in-one `./scripts/flash_dabao.sh bench-all-smoke` wizard + physical `PROG` + `python3 scripts/serial_peek.py --seconds 45` to clear `OK`, `OK HOLD`, `DENY`, piezo chimes, red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 CW/CCW detents. Fall back to isolated `buttons-piezo-smoke` or `encoder-switch-smoke` if debugging a single subsystem.
- **Step 5 (NEXT — SPRINT 1 GATE COMPLETION):** Flash `./scripts/flash_dabao.sh signet --hw-all`, verify `signet-proxy ping --usb /dev/ttyACM0`, run end-to-end `hook-claude --usb` (see [claude-settings.usb.example.json](claude-settings.usb.example.json)) and `demo-x402 --usb`, and run `signet-proxy verify-log` (plus a 1-byte tamper negative check). Sprint 2 items remain parked until this gate passes. [Wiring & bring-up reference](HARDWARE_PINOUT.md#monday-bring-up)
