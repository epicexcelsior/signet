---
name: signet-dabao-bringup
description: Verified CrossBar Dabao (Baochip-1x + Xous + BIO) build, safe flashing, SPI2/GPIO/BIO bring-up, and Orca Codex orchestration procedures for the Signet repository.
---

# Signet Dabao Bring-Up & Verification Runbook

Project-local procedural skill derived from verified lab runs and audits on `CrossBar Dabao` (`HMV91R`, Stepping `A0`) and `_refs/xous-core` (`96ea021`).

## 1. Xous Dabao Toolchain & Safe Flashing
- **Toolchain pin:** Upstream `_refs/xous-core` requires Rust `>= 1.94` (`AtomicU32::try_update` in `services/bao1x-hal-service/src/trng/dabao.rs`). Always invoke Xous builds with the side-by-side toolchain:
  ```bash
  cargo +1.100.1 xtask dabao <app...> --no-timestamp
  ```
- **Copy-based detached build (never symlink):** Symlinking `dabao-app/*` into `_refs/xous-core/apps-dabao/` breaks relative paths (`../../crates/signet-proto`). Use `./scripts/flash_dabao.sh <target> [--build-only] [--full]`, which copies all 8 `dabao-app/*` crates (so sibling `#[path = "..."]` modules resolve), rewrites `Cargo.toml` and `quad_encoder.bin` paths across `src/**/*.rs`, builds, and restores `_refs/xous-core` via an `EXIT` trap.
- **Heartbeat vs. interactive review deadline:** `signet-vault` enforces the 3-second host heartbeat (`heartbeat_deadline_ms`) on challenge arrival and for autonomous `T0` signing, while bounding interactive `T1`–`T3` physical review by `req.ttl_ms` (capped `<= 300 s`) with continuous hardware stop-switch polling so human scrolling/dialing never times out at 3 seconds.
- **Linux `BAOCHIP` flashing safety & boot1 USB trap (verified 2026-12-08):**
  - First custom flash (or after any kernel/loader change): copy `loader.uf2`, `xous.uf2`, AND `apps.uf2` with `sync` after each file.
  - For Signet, always use `./scripts/flash_dabao.sh signet --hw-all --full` when flashing is authorized. The [keystore ACL](../../../scripts/patches/README.md) depends on a matched system and app layout. Only smoke targets support app-only iterations.
  - Always `sync` and unmount (`udisksctl unmount -b /dev/sda1`) and verify `MOUNTPOINT` is empty **before** pressing `PROG`. On Linux, plugging USB-C back in causes Ubuntu to auto-mount `BAOCHIP` again — re-verify unmount before pressing `PROG`.
  - **Use physical `PROG` button, not serial `boot`:** Sending `boot` over `boot1` `/dev/ttyACM0` pulses `PC13` SE0 for only 20 ms (`_refs/xous-core/bao1x-boot/boot1/src/repl.rs:152-153`), which leaves Linux xHCI stuck on `1d50:6196` without re-enumerating `1d50:6197`. Press the physical `PROG` button (left switch next to USB-C) to boot Xous; if Xous boots on the OLED while `lsusb` still shows `1d50:6196`, force a Linux USB port reset (`sudo usbreset 1d50:6196` or `udisksctl mount -b /dev/sda1 || true` once Xous is booted) so Linux re-enumerates `1d50:6197`.
  - **Upstream `usb-bao1x` 64-byte `serial_rx` overwrite trap (verified 2026-12-09):** `_refs/xous-core/services/usb-bao1x/src/hw.rs:54,333` uses a single 64-byte `serial_rx` buffer between the USB IRQ and userspace `IrqSerialRx`. Send heartbeats up to 64 bytes in one write when possible. Pace larger host→Dabao writes in `<=32`-byte chunks with a `5 ms` gap (`crates/host-proxy/src/transport.rs:write_all_deadline`) AND use `usb.serial_wait_ascii(Some('\n'))` on the device side (`signet-comms`) to mitigate loss of multi-packet NDJSON frames.
  - Never unplug USB-C during a `boot1` updater run.
- **USB serial console contention:** Never bundle `dabao-console` together with `signet-comms` in `apps.uf2` — both contend for `usb-bao1x`'s single serial RX hook.

## 2. Verified Baochip-1x Hardware Driver Traps
- **Xous HAL startup race (`SERVER_NAME_BAO1X_HAL`, verified 2026-12-08):** Upstream `Hal::new()` (`_refs/xous-core/services/bao1x-hal-service/src/lib.rs:84`), `IoxHal::new()`, `UdmaGlobal::new()`, and `ClockManager::new()` call **non-blocking** `XousNames::request_connection(SERVER_NAME_BAO1X_HAL)`. Because `bao1x-hal-service` (PID 7) registers its name after logger init, a detached app that calls `Hal::new()` immediately panics with `ServerNotFound` before drawing any OLED pixel or sending USB bytes (while `usb-bao1x` PID 6 still enumerates `1d50:6197`). **Prevention:** Always call `signet_oled::wait_for_hal()` (`XousNames::request_connection_blocking(SERVER_NAME_BAO1X_HAL)`) before any `Hal::new()`, `IoxHal::new()`, `Buttons::new()`, `StopSwitch::new()`, `Encoder::try_new()`, or `Ssd1309::init()` call.
- **SPI2 `DC`/`A0` timing invariant (`COM-OLED2.42`, SSD1309):** On Baochip-1x UDMA SPIM, `tx_data_await` can return before the final byte finishes shifting out on the wire. Always allocate equal TX and dummy-RX IFRAM buffers and use `spim.txrx_data_async(...)` + `spim.txrx_await(false)` before toggling `PC2` (`A0`/DC). Wait ~200 ms after boot before `Ssd1309::init(&tt)`.
- **Bring-up observability & 830-point breadboard traps (verified 2026-12-08):**
  - Initialize the verified OLED **first** and emit staged on-screen progress (`1/4`..`4/4`) plus a 1 Hz USB-CDC heartbeat (`usb_log` silently drops one-shot boot messages sent before `UsbDeviceState::Configured`).
  - On 830-point breadboards, explicitly tie a Dabao `GND` pin (`Pin 33`/`38`/`13`) to the breadboard blue `−` rail and bridge any center rail break at column 30; verify OLED Pins 1 (`VSS`), 2 (`VDD`), and 4 (`A0`) are not bunched next to Pin 7 (`D0`) / Pin 8 (`D1`).
- **Locked Screen #1 SPI2 pins (verified live 2026-12-07 & 2026-12-08):** `PC0` SCLK (`AF2`), `PC1` MOSI (`AF2`), `PC2` DC (`Gpio`), `PC3` CS (`AF2`), `PC12` RST (`Gpio`), `3.3V` (Pin 36), `GND` (Pin 13). Never wire 5V (`VBUS`) or reserved pins (`PC13`, `PB13`, `PB14`, `PB11`, `PB12`, `PB4`).
- **BIO Quadrature Encoder (`bio/quad_encoder/`):**
  - Build with `uv run --with ziglang==0.15.2 python3 -m ziglang build -Dmodule=quad_encoder -Demit-listing=false` inside `_refs/bio-sim/sw/` so `clang2rustasm.py` auto-patches PicoRV32 BUG1/BUG2 errata.
  - Simulate against unmodified ASIC RTL via `CONTAINER_ENGINE=docker ./container-run configs/quad_encoder.jsonc` (requires `ghcr.io/baochip/bio-sim:latest` tagged `bio-sim`).
  - Hardware clock divider note: `ClockMode::TargetFreqInt` uses a 16-bit integer divider off 700 MHz `fclk` (min ~10.7 kHz). For physical mechanical ALPS encoders, use `20_000 Hz` (50 µs/sample) with `debounce_samples = 16` (`0.8 ms` debounce).
- **Live serial peek:** Use `python3 scripts/serial_peek.py --seconds 5` (pure stdlib; tolerates USB re-enumeration after `PROG`/`RESET`).

## 3. Orca Codex Orchestration Gotcha (Local Machine)
- This host's interactive bash defines `alias codex='codex --yolo'`, which collides with Orca's automatic `--dangerously-bypass-approvals-and-sandbox` injection (`cannot be used multiple times`).
- Workaround: create a plain shell terminal (`orca terminal create --environment local --worktree current --json`), send `codex -m gpt-6.2-sol -c model_reasoning_effort="high"` via `orca terminal send --enter`, dismiss any Codex update banner with Escape (`\x1b`), wait for `tui-idle`, then attach via `orca orchestration worker-start --terminal <handle>`.
