# Signet — Project Context & Live Status

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal, and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS).

## Dual-Sprint Goals & Deadlines

| Sprint | Milestone | Target Date | Scope |
|---|---|---|---|
| **Sprint 1** | Pre-Berlin Freeze | Thu Dec 10, 2026 | Dabao breadboard prototype with a display, ALPS encoder on BIO Core 0, physical stop switch, OK/DENY buttons, Claude Code `PreToolUse` hook, and hostile `x402` demo. |
| **Sprint 1** | CrossBar Dabao Hackathon Submission | Tue Dec 15, 2026, 21:00 ET | Demo video, reproducible build, audited protocol and threat model, tamper-evident audit log, and BIO RTL and Xous process-boundary evidence. |
| **Sprint 2** | LMU SWH Final Deliverable | Sun Jan 17, 2027 | Enclosure/CAD integration, ESP32-C6 Rust BLE bridge for untethered approval, and OpenSK FIDO2 storage shim evaluation from `apps-baosec`. |

## Active Stage Gate

- **`ACTIVE STAGE GATE` (Sprint 1 — PASSED ON REAL SILICON 2026-12-09):** Verified live on the unified 830-point breadboard with CrossBar Dabao (`HMV91R`, `1d50:6197`):
  1. **PASSED:** `bench-all-smoke` (Steps 3+4: `OK`, `OK HOLD`, `DENY`, piezo confirm/danger chimes, fail-closed `PC8` `KILL_SWITCH`/`ARMED`, and BIO Core 0 `ENC_A`/`ENC_B` CW/CCW detents), and
  2. **PASSED:** `signet --hw-all` over USB-C (Step 5: live `signet-proxy ping --usb /dev/ttyACM0`, `hook-claude --usb` T3 `git push --force` DENY, `demo-x402 --usb` `$0.05` T0 EIP-3009 ALLOW + `$45.00` T3 trap DENY, hardware RRAM OWC increment `$0.00 -> $0.05`, and `verify-log` including 1-byte tamper rejection).
- **Next physical milestone (Berlin travel-proofing):** Transfer the verified breadboard circuit onto perfboard using [PERFBOARD_GUIDE.md](PERFBOARD_GUIDE.md) and re-verify `signet-proxy ping --usb /dev/ttyACM0` (0 OWC ticks).
- **Resilience & hardening backlog:** See [RESILIENCE_TODO.md](RESILIENCE_TODO.md) for the permanent fixes tracked from real-silicon bring-up (upstream `usb-bao1x` RX ring buffer, `udev` `/dev/signet-dabao` + `1d50:6196` auto-recovery, HAL CI lint, OLED USB status footer, and `signet-proxy doctor`).
- **Sprint 2 / Parked Scope (kept separate until after Berlin / CrossBar submission):** `ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, and `Path B GPIO-HIL`. See [Owned Hardware Inventory & Pin Reserve](HARDWARE_PINOUT.md#owned-hardware-inventory--pin-reserve-sprint-2-parked).

## Live Status (2026-12-09 — Sprint 1 Full Silicon Gate PASSED)

- **`LIVE ON SILICON` (verified on physical Dabao `HMV91R`):**
  - **Step 1 PASS (2026-12-07):** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) verified live over USB-C.
  - **Step 2 PASSED (2026-12-07 isolated & 2026-12-08 unified breadboard):** 2.42" yellow **JOY-IT `COM-OLED2.42`** (SSD1309, 4-wire SPI2 on `PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`) verified live.
  - **Steps 3 & 4 PASSED (2026-12-09):** `bench-all-smoke` cleared all 5 physical controls on the unified 830-point breadboard (`BTN_OK` `PC7`, `BTN_DENY` `PB1`, `PIEZO` `PB2`, `ENC_A` `PC10`/`BIO26`, `ENC_B` `PC9`/`BIO25`, `KILL_SWITCH` `PC8`). [Canonical wiring tables](HARDWARE_PINOUT.md#5-locked-step-3-wiring-table-btn_ok-btn_deny-piezo)
  - **Step 5 PASSED (2026-12-09):** `signet --hw-all` (`signet-comms` + MMU-isolated `signet-vault`) verified live over `/dev/ttyACM0` (`1d50:6197`). Hardware-provisioned secp256k1 pubkey: `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b`. `./scripts/berlin_demo.sh --usb /dev/ttyACM0` passed end-to-end (Row 1 `tool_call T3 DENY`, Row 2 `x402_payment T0 ALLOW` with 65-byte EIP-3009 sig + hardware OWC slot `128` incremented `0 -> 5` ticks / `$0.05`, Row 3 `x402_payment T3 DENY`, `verify-log` + 1-byte tamper negative check).
- **`PENDING ON SILICON`:**
  - Perfboard transfer & post-solder `ping --usb /dev/ttyACM0` check ([PERFBOARD_GUIDE.md](PERFBOARD_GUIDE.md)).
  - Physical `PC8` red-toggle mid-prompt `KILL_SWITCH` override check on `signet --hw-all`.
- **`COMPILED / SIMULATED` (host, RTL, and `--build-only` firmware):**
  - **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
  - **Protocol (`crates/signet-proto`):** `#![no_std]` + `alloc`; passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](PROTOCOL.md)
  - **Host proxy (`crates/host-proxy`):** Passes **45 workspace tests** (`4` host unit + `29` host integration including `13` Linux PTY USB-CDC loopback tests + `12` protocol), `clippy -D warnings`, and `rustfmt`. Real Unix/Linux `UsbSerialTransport` (`termios` + `poll` + 3s heartbeat + `1d50:6196` `boot1` sysfs diagnostics + 32 B / 5 ms USB-CDC pacing) wired into `signet-proxy ping --usb`, `doctor --usb`, `hook-claude --usb`, and `demo-x402 --usb`. [Lab log](LAB_LOG.md)
  - **BIO (`bio/quad_encoder/`):** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation proof](bio_sim_proof.txt)
  - **Xous Dabao firmware (`dabao-app/`):** Shared `signet-oled` SPI2 driver + `wait_for_hal()` blocking startup barrier (enforced by [scripts/check_all.sh](../scripts/check_all.sh)), OLED-enabled `buttons-piezo-smoke` (Step 3), `encoder-switch-smoke` (Step 4), guided all-in-one `bench-all-smoke` (Steps 3+4), `signet-comms` (`serial_wait_ascii(Some('\n'))` + HAL barrier), and `signet-vault` (`hw-oled` & `hw-controls`). All 5 UF2 targets compile with 0 Signet warnings via `./scripts/flash_dabao.sh <target> --build-only`. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](THREAT_MODEL.md#trust-boundaries)
  - **Bench tooling & runbooks:** Offline check gate [check_all.sh](../scripts/check_all.sh), safe flasher [flash_dabao.sh](../scripts/flash_dabao.sh), serial reader [serial_peek.py](../scripts/serial_peek.py), live-USB Claude hook template [claude-settings.usb.example.json](claude-settings.usb.example.json), regenerated 4200×3100 annotated wiring guides in [hardware_photos/](hardware_photos/) (`step2-oled-spi-wiring.png`, `step3-buttons-piezo-wiring.png`, `step4-encoder-killswitch-wiring.png`), perfboard transfer checklist [PERFBOARD_GUIDE.md](PERFBOARD_GUIDE.md), and updated runbook [.agents/skills/signet-dabao-bringup/SKILL.md](../.agents/skills/signet-dabao-bringup/SKILL.md).

## Locked Pre-Berlin Sprint Order (Before Thu Dec 10 AM)

- **Step 2 (PASSED — `LIVE ON SILICON` 2026-12-07 & 2026-12-08):** OLED SPI2 animated splash + wave (`COM-OLED2.42` + `dabao-app/oled-smoke`) confirmed live on the full 830-point breadboard.
- **Steps 3 & 4 (PASSED — `LIVE ON SILICON` 2026-12-09):** Guided `./scripts/flash_dabao.sh bench-all-smoke` cleared all 5 physical controls (`OK`, `OK HOLD`, `DENY`, piezo chimes, fail-closed `PC8` red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 CW/CCW detents) on the unified 830-point breadboard.
- **Step 5 (PASSED — `LIVE ON SILICON` 2026-12-09):** `signet --hw-all` passed `signet-proxy ping --usb /dev/ttyACM0`, `./scripts/berlin_demo.sh --usb /dev/ttyACM0` (`hook-claude --usb`, `demo-x402 --usb`, hardware RRAM OWC `$0.00 -> $0.05`, and `verify-log` + 1-byte tamper negative check). **Next:** transfer circuit onto perfboard ([PERFBOARD_GUIDE.md](PERFBOARD_GUIDE.md)), run `signet-proxy doctor --usb /dev/ttyACM0` (0 OWC ticks), and verify mid-prompt `PC8` `KILL_SWITCH` override. Sprint 2 items remain parked until after Berlin / CrossBar submission. [Wiring & bring-up reference](HARDWARE_PINOUT.md#monday-bring-up)

## Hardware OWC Demo Budget & Rehearsal Rules

- **Verified OWC slot & spend math (`dabao-app/signet-vault/src/main.rs`, `crates/signet-proto/src/policy.rs`, `_refs/xous-core`):**
  - `SIGNET_SPEND_OWC_OFFSET = bao1x_api::APP_OWC_BEGIN` (`128`), inside the 128 application OWC slots (`128..=255`; `MAX_ONEWAY_COUNTERS = 256`; bootloader/Xous system slots occupy `0..=127`).
  - `OWC_QUANTUM_MICRO_USDC = 10_000` (`$0.01` USDC per tick), `DEFAULT_MAX_PER_CALL_MICRO_USDC = 100_000` (`$0.10`), and `DEFAULT_MAX_CUMULATIVE_MICRO_USDC = 1_000_000` (`$1.00`).
  - Autonomous `T0` cumulative ceiling = `1_000_000` micro-USDC = `$1.00` = **`100` OWC ticks** = at most **20** live `$0.05` `demo-x402` `/api/quote` approvals (`5` ticks each). **Current live silicon state (2026-12-09):** `5` ticks (`$0.05`) consumed by the Step 5 gate run → **`95` ticks (`$0.95` / `19` more `$0.05` T0 runs) remaining on slot `128`**. Starting on call **#21**, `projected > max_cumulative_micro_usdc` escalates **every subsequent payment to `T3`** (`EscalationReason::CumulativeQuotaExceeded`).
- **Physical hardware slot width, endurance & bounds checks:**
  - Each hardware OWC slot is a 256-bit (`32`-byte) RRAM line (`ONEWAY_LEN = 32`, `COUNTER_STRIDE_U32 = 8`) exposed as a `u32` monotonic counter with a physical RRAM wear-out ceiling of **`ONEWAY_MAX_VALUE = 10_000` ticks** (`_refs/xous-core/libs/bao1x-hal/src/acram.rs:28`).
  - Upstream `keystore` (`services/keystore/src/platform/baosec/server.rs:130-164`) validates `OWC_MAGIC_INC`/`OWC_MAGIC_GET`, checks `offset < MAX_ONEWAY_COUNTERS` (`256`), and rejects `offset < APP_OWC_BEGIN` (`128`) with `OneWayErr::OutOfBounds` when `owc-inc` is disabled. `OneWayCounter::inc()` (`acram.rs:173-191`) performs a readback check (`ending_value != starting_value + 1` after `cache_flush()`) and returns `Err(OneWayErr::IncFail)` on wear-out/write failure, but does **not** pre-check `ONEWAY_MAX_VALUE` before writing.
  - `signet-vault` enforces `MAX_OWC_TICKS = 10_000` (compile-time asserted equal to `ONEWAY_MAX_VALUE` under `hw-controls`, and `SIGNET_SPEND_OWC_OFFSET` asserted within `APP_OWC_BEGIN..MAX_ONEWAY_COUNTERS`) via a `get_owc` + `checked_add` pre-check before entering the hardware `inc_owc` loop. On any OWC read error, wear-limit overflow, or mid-loop increment failure, `signet-vault` calls `resync_after_commit_failure()`, latches `counter_faulted = true`, returns an unsigned `Decision::Deny`, and blocks all subsequent approvals until vault restart.
- **Safe demo-rehearsal rules (mandatory):**
  - **ALWAYS** run `./scripts/berlin_demo.sh --sim` for rehearsals, prompt iteration, and CI (`MockTuiTransport`, zero hardware ticks burned).
  - **NEVER** loop live `T0` payments against Dabao silicon (`HMV91R`): every live `$0.05` `T0` approval permanently burns **5** irreversible hardware OWC ticks on slot `128`, and manually approving a `$45.00` `T3` trap would permanently burn **4,500** ticks (45% of slot `128`'s RRAM endurance). Reserve `./scripts/berlin_demo.sh --usb /dev/ttyACM0` for Step 5 gate verification and final Berlin live checks.
  - **OWC epoch slot rotation (escape hatch without weakening security):** If slot `128` ever reaches the `100`-tick (`$1.00`) autonomous `T0` ceiling across live demos, rotate `SIGNET_SPEND_OWC_OFFSET` in `dabao-app/signet-vault/src/main.rs` to the next unused application OWC slot (`129..=255`) and increment `policy_epoch` in tandem. This starts a clean hardware spend epoch on a fresh monotonic RRAM counter without bypassing or weakening hardware OWC enforcement.
