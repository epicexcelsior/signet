# Signet — Project Context & Live Status

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal, and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS).

## Dual-Sprint Goals & Deadlines

| Sprint | Milestone | Target Date | Scope |
|---|---|---|---|
| **Sprint 1** | Pre-Berlin Freeze | Thu Dec 10, 2026 | Dabao breadboard prototype with a display, ALPS encoder on BIO Core 0, physical stop switch, OK/DENY buttons, Claude Code `PreToolUse` hook, and hostile `x402` demo. |
| **Sprint 1** | CrossBar Dabao Hackathon Submission | Tue Dec 15, 2026, 21:00 ET | Demo video, reproducible build, audited protocol and threat model, tamper-evident audit log, and BIO RTL and Xous process-boundary evidence. |
| **Sprint 2** | LMU SWH Final Deliverable | Sun Jan 17, 2027 | Enclosure/CAD integration, ESP32-C6 Rust BLE bridge for untethered approval, and OpenSK FIDO2 storage shim evaluation from `apps-baosec`. |

## Live Status (2026-12-07 — Step 2 OLED SPI2 PASS)

- **Physical hardware:**
  - **Step 1 PASS:** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) verified live over USB-C.
  - **Step 2 PASS (Tonight):** 2.42" yellow **JOY-IT `COM-OLED2.42`** (SSD1309, 4-wire SPI2 on `PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`) soldered, breadboarded, and **lit up on first try** displaying `SIGNET DABAO / SSD1309 SPI2 OK / 3.3V STEP 2 PASS` + live 1 Hz checkerboard via `dabao-app/oled-smoke` (`loader.uf2` + `xous.uf2` + `apps.uf2` matched; future updates only need `apps.uf2`).
- **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
- **Protocol:** `signet-proto` requires `alloc` and passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](PROTOCOL.md)
- **Host proxy:** Passes 16 tests (`1` unit + `15` integration), `clippy -D warnings`, and `rustfmt`. `UsbSerialTransport` remains a fail-closed stub until Step 5 USB-CDC integration. [Verification results](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes)
- **BIO:** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation details](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes)
- **Xous:** Verified `oled-smoke` live on silicon + detached `signet-comms` + `signet-vault` UF2 build (`cargo +1.100.1 xtask dabao ...`). Serial peek helper added at `scripts/serial_peek.py`. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](THREAT_MODEL.md#trust-boundaries)

## Locked Pre-Berlin Sprint Order (Before Thu Dec 10 AM)

- **Step 2 (Mon Dec 7 Night — DONE):** OLED SPI2 banner **PASS** (`COM-OLED2.42` + `dabao-app/oled-smoke`).
- **Step 3 (Tue Dec 8 AM):** OK/DENY tactile buttons + piezo buzzer isolated test (disconnect OLED or isolate GPIO inputs cleanly first).
- **Step 4 (Tue Dec 8 PM):** ALPS 360-deg rotary encoder (`bio/quad_encoder` on BIO Core 0) + red-cap toggle stop switch.
- **Step 5 (Wed Dec 9):** End-to-end `host-proxy` <-> Dabao over `/dev/ttyACM0` (Claude Code `PreToolUse` hook + `$45` x402 trap + independent signature verification). [Wiring & bring-up reference](HARDWARE_PINOUT.md#monday-bring-up)
