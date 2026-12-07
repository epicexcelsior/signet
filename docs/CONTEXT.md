# Signet — Project Context & Live Status

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal, and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS).

## Dual-Sprint Goals & Deadlines

| Sprint | Milestone | Target Date | Scope |
|---|---|---|---|
| **Sprint 1** | Pre-Berlin Freeze | Thu Dec 10, 2026 | Dabao breadboard prototype with a display, ALPS encoder on BIO Core 0, physical stop switch, OK/DENY buttons, Claude Code `PreToolUse` hook, and hostile `x402` demo. |
| **Sprint 1** | CrossBar Dabao Hackathon Submission | Tue Dec 15, 2026, 21:00 ET | Demo video, reproducible build, audited protocol and threat model, tamper-evident audit log, and BIO RTL and Xous process-boundary evidence. |
| **Sprint 2** | LMU SWH Final Deliverable | Sun Jan 17, 2027 | Enclosure/CAD integration, ESP32-C6 Rust BLE bridge for untethered approval, and OpenSK FIDO2 storage shim evaluation from `apps-baosec`. |

## Live Status (2026-12-07)

- **Physical hardware:** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) connected and verified live over USB-C (`BAOCHIP` mass storage + `/dev/ttyACM0` factory Xous `dabao-console`). Screen #1 confirmed as **JOY-IT `COM-OLED2.42` (2.42" SSD1309, factory 4-wire SPI: `R19(0)` + `R21(0)` populated)** and locked to `SPI2` (`PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`). Hardware photos and annotated wiring guide saved in `docs/hardware_photos/`.
- **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
- **Protocol:** `signet-proto` requires `alloc` and passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](PROTOCOL.md)
- **Host proxy:** Passes 16 tests (`1` unit + `15` integration), `clippy -D warnings`, and `rustfmt`. `UsbSerialTransport` remains a fail-closed stub until Dabao USB-CDC integration. [Verification results](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes)
- **BIO:** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation details](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes)
- **Xous:** Both reference `dabao-console` and detached `signet-comms` + `signet-vault` UF2 builds verified (`cargo +1.100.1 xtask dabao ...`). Physical I/O drivers (SSD1309 SPI2, BIO encoder, stop-switch/buttons) and live USB-CDC integration are next. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](THREAT_MODEL.md#trust-boundaries)

## Next lab actions

1. **Physical prep & Screen #1 wiring:** Solder 2.54 mm pin headers onto Dabao and `COM-OLED2.42` (if not already on a second board), wire the 7 SPI wires with USB-C unplugged following [step2-oled-spi-wiring.png](hardware_photos/step2-oled-spi-wiring.png), and visually inspect before plugging USB-C back in.
2. **Screen #1 SPI2 smoke test:** Build and flash a minimal SSD1309 SPI2 test pattern onto Dabao and confirm the 2.42" OLED lights up cleanly.
3. **ALPS encoder alone -> full integration:** Disconnect display, test `bio/quad_encoder` on BIO Core 0 with the physical ALPS encoder, then integrate display + encoder + stop-switch + buttons + live `UsbSerialTransport` one peripheral at a time. [Wiring, probes, and flashing sequence](HARDWARE_PINOUT.md#monday-bring-up)
