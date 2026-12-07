# Signet — Project Context & Live Status

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal, and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS).

## Dual-Sprint Goals & Deadlines

| Sprint | Milestone | Target Date | Scope |
|---|---|---|---|
| **Sprint 1** | Pre-Berlin Freeze | Thu Dec 10, 2026 | Dabao breadboard prototype with a display, ALPS encoder on BIO Core 0, physical stop switch, OK/DENY buttons, Claude Code `PreToolUse` hook, and hostile `x402` demo. |
| **Sprint 1** | CrossBar Dabao Hackathon Submission | Tue Dec 15, 2026, 21:00 ET | Demo video, reproducible build, audited protocol and threat model, tamper-evident audit log, and BIO RTL and Xous process-boundary evidence. |
| **Sprint 2** | LMU SWH Final Deliverable | Sun Jan 17, 2027 | Enclosure/CAD integration, ESP32-C6 Rust BLE bridge for untethered approval, and OpenSK FIDO2 storage shim evaluation from `apps-baosec`. |

## Live Status (2026-12-07 — Step 2 Live PASS + Overnight Steps 3–5 Software Ready)

- **Physical hardware:**
  - **Step 1 PASS:** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) verified live over USB-C.
  - **Step 2 PASS (Live on Silicon):** 2.42" yellow **JOY-IT `COM-OLED2.42`** (SSD1309, 4-wire SPI2 on `PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`) soldered, breadboarded, and verified live with animated `SIGNET` shield splash + ~14 FPS wave (`loader.uf2` + `xous.uf2` + `apps.uf2` matched; future updates only need `apps.uf2`).
- **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
- **Protocol (`crates/signet-proto`):** `#![no_std]` + `alloc`; passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](PROTOCOL.md)
- **Host proxy (`crates/host-proxy`):** Passes **37 workspace tests** (`1` host unit + `24` host integration including `9` new Linux PTY USB-CDC loopback tests + `12` protocol), `clippy -D warnings`, and `rustfmt`. Real Unix/Linux `UsbSerialTransport` (`termios` + `poll` + 3s heartbeat) wired into `signet-proxy ping --usb`, `hook-claude --usb`, and `demo-x402 --usb`. [Lab log](LAB_LOG.md)
- **BIO (`bio/quad_encoder/`):** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation proof](bio_sim_proof.txt)
- **Xous Dabao firmware (`dabao-app/`):** Extracted shared `signet-oled` SPI2 driver (0 warnings), added isolated `buttons-piezo-smoke` (Step 3) and `encoder-switch-smoke` (Step 4), wired live `hw-oled` & `hw-controls` into `signet-vault` (with heartbeat-gated entry + `req.ttl_ms` interactive human review), and compile-verified all 4 UF2 targets cleanly via `./scripts/flash_dabao.sh <target> --build-only`. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](THREAT_MODEL.md#trust-boundaries)
- **Bench tooling & runbooks:** Added safe one-command flasher [flash_dabao.sh](../scripts/flash_dabao.sh), serial log reader [serial_peek.py](../scripts/serial_peek.py), annotated photo wiring guides for Steps 2–4 in [hardware_photos/](hardware_photos/), and project-local runbook skill [.agents/skills/signet-dabao-bringup/SKILL.md](../.agents/skills/signet-dabao-bringup/SKILL.md).

## Locked Pre-Berlin Sprint Order (Before Thu Dec 10 AM)

- **Step 2 (Mon Dec 7 Night — DONE):** OLED SPI2 animated splash + wave **PASS** (`COM-OLED2.42` + `dabao-app/oled-smoke`).
- **Step 3 (Tue Dec 8 AM — READY TO WIRE & FLASH):** OK/DENY tactile buttons + piezo buzzer isolated test ([step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png) + `./scripts/flash_dabao.sh buttons-piezo-smoke`).
- **Step 4 (Tue Dec 8 PM — READY TO WIRE & FLASH):** ALPS 360-deg rotary encoder (`bio/quad_encoder` on BIO Core 0) + red-cap toggle stop switch ([step4-encoder-switch-wiring.png](hardware_photos/step4-encoder-switch-wiring.png) + `./scripts/flash_dabao.sh encoder-switch-smoke`).
- **Step 5 (Wed Dec 9 — READY FOR INTEGRATION):** End-to-end `host-proxy` <-> Dabao over `/dev/ttyACM0` (`./scripts/flash_dabao.sh signet --hw-all` + `signet-proxy ping/hook-claude/demo-x402 --usb /dev/ttyACM0` + `verify-log`). [Wiring & bring-up reference](HARDWARE_PINOUT.md#monday-bring-up)
