# Signet Morning Handoff Bundle

- **Generated (UTC):** `2026-12-09T00:56:29Z`
- **Branch:** `overnight/sprint1-hardening`
- **HEAD:** `b1c5a8f` (working tree has uncommitted changes)
- **Regenerate:** `./scripts/handoff.sh`

---

# Signet Overnight Sprint 1 Hardening Report

- **Branch:** `overnight/sprint1-hardening`
- **Date (UTC):** `2026-12-09`
- **Hardware Guardrail:** Zero physical hardware touches (CrossBar Dabao `HMV91R` unplugged throughout; zero USB flashes, zero `/dev/ttyACM0` access, zero hardware OWC ticks burned; `_refs/xous-core` unmodified; `docs/HARDWARE_PINOUT.md` untouched in Milestone 4).

## 1. Executive Summary (Milestones 1–4)

| Milestone | Commit | Scope Delivered |
|---|---|---|
| **M1 — Stage Gate & Anti-Drift Lock** | `49d549c` | Locked canonical Sprint 1 Active Stage Gate & Sprint 2 scope fence across repo docs (`AGENTS.md`, `docs/CONTEXT.md`, `docs/HARDWARE_PINOUT.md`, `docs/PROTOCOL.md`, `docs/ADR.md`, `docs/THREAT_MODEL.md`, `docs/SESSION_DIGEST.md`, `dabao-app/README.md`) and added `docs/claude-settings.usb.example.json`. |
| **M2 — Independent Crypto Anti-Lie Proof** | `fd8c459` | Built pure-Python verifier (`scripts/verify_crypto_independent.py`) + proof log (`docs/crypto_verify_proof.txt`) checking `EIP-712` / `EIP-3009`, `SIGNET_RECEIPT_V1`, `SIGNET_AUDIT_V2` SHA-256 chain, live Rust `k256` signatures, and 9 automated negative tamper/malleability/recovery-parity break-it tests. |
| **M3 — Offline Berlin Demo & OWC Guard** | `b1c5a8f` | Added offline demo harness (`scripts/berlin_demo.sh` supporting `--sim` and `--usb`), added `--sim-key-file` to `signet-proxy` (unified simulator signer across hook + x402 with negative tests), added `MAX_OWC_TICKS = 10_000` (`ONEWAY_MAX_VALUE`) wear-limit pre-check + compile-time assertions in `dabao-app/signet-vault`, and documented OWC demo budget rules in `docs/CONTEXT.md`. |
| **M4 — Submission Polish & Handoff Bundle** | *(working tree -> final audit & commit)* | Audited upstream Dabao `keystore` + Xous `msg.sender.pid()` (read-only) and authored [docs/KEYSTORE_ACL_PLAN.md](docs/KEYSTORE_ACL_PLAN.md), created root [README.md](README.md), added portable [scripts/handoff.sh](scripts/handoff.sh), updated [docs/LAB_LOG.md](docs/LAB_LOG.md), and generated this report + `HANDOFF.md`. |

## 2. Verification Suite Results

### `LIVE ON SILICON`
- **None during this overnight run** (board intentionally unplugged). Existing silicon baselines remain Step 1 (`HMV91R` `boot1` + Xous console) and Step 2 (`COM-OLED2.42` SPI2 on isolated and unified 830-pt breadboard).

### `COMPILED / SIMULATED` (Executed & Verified on `overnight/sprint1-hardening`)

| Check Command | Exit Code | Observed Output |
|---|---:|---|
| `cargo test --workspace` | `0` | **38/38 PASS** (`1` `host-proxy` unit + `25` `host-proxy` integration incl. `9` Linux PTY USB-CDC loopback + `12` `signet-proto` golden vectors). |
| `cargo clippy --workspace --all-targets -- -D warnings` | `0` | Clean (`0` warnings, `0` errors). |
| `cargo fmt --all -- --check` | `0` | Clean (no formatting diffs). |
| `python3 -B scripts/verify_crypto_independent.py` | `0` | `ALL INDEPENDENT CRYPTOGRAPHIC PROOFS PASSED (POSITIVE + 9 NEGATIVE BREAK-IT TESTS)` — Part 1 golden vectors (32/32B typehash match vs. `eip3009.rs`), Part 2 live Rust `k256` simulator rows + `SIGNET_AUDIT_V2` chain, Part 3 `9/9` negative rejections (`value^1`, `to^1`, `nonce^1`, `ALLOW->DENY`, `eip3009_sig^1`, high-S 65B, high-S 64B, invalid `v=155`, valid-range `v` parity flip `27 -> 28`). |
| `./scripts/berlin_demo.sh --sim` | `0` | `ALL STEPS PASSED (mode=sim | rows=3)` — Step 3 blocked `git push --force origin main` (`T3 DENY`, bare remote `main` SHA unchanged); Step 4 `/api/quote` `HTTP 200` `T0 ALLOW` + `/api/trap` `HTTP 402` `T3 DENY`; Step 5 `verify-log` verified 3 pinned hash-chained rows and rejected 1-byte SQLite tampered copy (`exit=1`, `row 2 tampered`). |
| `./scripts/flash_dabao.sh signet --hw-all --build-only` | `0` | Clean post-Milestone-3 UF2 compile with OWC wear-limit guard (`apps.uf2` = `1,189,376 B`, `0` Signet compiler warnings, `_refs/xous-core` restored clean; zero hardware touches). |
| `bash -n scripts/*.sh` | `0` | Clean syntax across `berlin_demo.sh`, `flash_dabao.sh`, and `handoff.sh`. |
| `git -C _refs/xous-core status -sb` | `0` | `## dev...origin/dev` (completely clean, zero modifications). |

### `PENDING ON SILICON`
- Step 3+4 unified breadboard smoke verification (`bench-all-smoke`) on physical Dabao `HMV91R`.
- Step 5 end-to-end USB-C approval, physical `PC8` `KILL_SWITCH` test, and silicon-signed audit-log verification (`signet --hw-all` + `./scripts/berlin_demo.sh --usb /dev/ttyACM0`).

## 3. Adversarial Audit Findings & Fixes (Milestones 1–4)

Every milestone passed a separate read-only adversarial review before commit; all findings were resolved prior to committing:

- **Milestone 1 (fixed before `49d549c`):**
  - **1 BLOCKER:** `dabao-app/README.md` still described isolated-only Step 3/4 breadboard bring-up, drifting from the unified breadboard `bench-all-smoke` workflow — aligned with canonical docs.
  - **2 MINORs:** Added missing `bench-all-smoke` reference to `docs/PROTOCOL.md` and updated stale OLED phrasing in `docs/ADR.md` to reflect live-verified Step 2 SPI2 status vs. pending Step 5 display check.
- **Milestone 2 (fixed before `fd8c459`):**
  - **1 BLOCKER:** `verify_crypto_independent.py` previously invoked `cargo run` inside a timing-sensitive window where cold compilation could skew/timeout demo validity checks — switched to `cargo build --quiet` followed by executing `target/debug/signet-proxy` directly.
  - **3 MINORs:** Added **Neg 9** (valid-range `v` parity flip `27 <-> 28` verifying wrong-signer recovery rejection), upgraded `eip3009.rs` typehash cross-check to exact 32/32-byte verification, and clarified the Part 2 banner to state `HOST SIMULATOR TRANSPORT — ZERO CRYPTO MOCKS`.
- **Milestone 3 (fixed before `b1c5a8f`):**
  - **1 BLOCKER:** `scripts/berlin_demo.sh --usb` did not assert `armed=true` on the initial `ping --usb` preflight or diagnose a mid-prompt unsigned `KILL_SWITCH` receipt — added explicit `armed=true` preflight check and clear `KILL_SWITCH` operator diagnostics.
  - **5 MINORs:** Tightened `dabao-app/signet-vault` compile-time OWC bounds guard to `#[cfg(all(feature = "board-dabao", feature = "hw-controls"))]`, asserted `*tampered*` in the `berlin_demo.sh` tamper-rejection check, asserted `effective_tier=T0` and exact 3-row audit count, expanded `--sim-key-file` negative tests (bad length / all-zero key / `--usb` conflict), and updated `docs/CONTEXT.md` to the verified `38` workspace test count.
- **Milestone 4 (fixed before commit):**
  - **2 BLOCKERs:** Corrected `docs/KEYSTORE_ACL_PLAN.md` `xous-names` `max_conns = Some(1)` behavior and citations (`CheckedHashMap::connect` at `L172-L183`, `Opcode::Lookup` immediate `Err(ServerNotFound)` at `L457-L497` vs. `Opcode::BlockingConnect` indefinite wait in `waiting_connections` at `L293-L321`/`L446-L454`), and logged fresh post-Milestone-3 `./scripts/flash_dabao.sh signet --hw-all --build-only` compile proof (`1,189,376 B`, `0` Signet warnings) in both `docs/OVERNIGHT_REPORT.md` and `docs/LAB_LOG.md`.
  - **2 MINORs:** Added relative Markdown link rebasing for embedded `docs/*.md` sections in `scripts/handoff.sh` so all links resolve cleanly from repo-root `HANDOFF.md`, and corrected the Milestone 3 `--sim-key-file` negative-test description above.

## 4. 5-Minute Wednesday Morning Live-Silicon Checklist

> **Safety Reminder:** Unplug USB-C before touching any breadboard wire. Never connect `VBUS` (5V, Pin 40) to any logic pin. Always let `./scripts/flash_dabao.sh` complete `sync` + `udisksctl unmount` before pressing `PROG`.

1. **Power, ground & stop-switch pre-check:**
   - Visually verify 830-point breadboard `3V3` (Pin 36) rail, common `GND` tie to Dabao `GND`, zero 5V (`VBUS`) on logic pins, and `PC8` red toggle orientation (**closed to `GND` = `ARMED`**, **open = `KILL_SWITCH`**).
2. **Verify Steps 3+4 on unified breadboard (`bench-all-smoke`):**
   - Plug in Dabao USB-C, tap `RESET` (so `BAOCHIP` mounts), then run:
     ```bash
     ./scripts/flash_dabao.sh bench-all-smoke
     ```
   - Press `PROG` once safely unmounted, then run:
     ```bash
     python3 scripts/serial_peek.py --seconds 45
     ```
   - Complete all 5 on-screen OLED checkmarks: `OK` tap, `OK HOLD`, `DENY`, red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 encoder `CW`/`CCW` detents.
3. **Flash & ping production Sprint 1 firmware (`signet --hw-all`):**
   - Tap `RESET`, flash:
     ```bash
     ./scripts/flash_dabao.sh signet --hw-all
     ```
   - Press `PROG`, build release proxy if needed, and confirm `armed=true`:
     ```bash
     target/release/signet-proxy ping --usb /dev/ttyACM0
     ```
4. **Run live end-to-end demo over USB-C (Step 5 gate):**
   - Run:
     ```bash
     ./scripts/berlin_demo.sh --usb /dev/ttyACM0
     ```
   - **Hardware OWC budget reminder:** Each live `$0.05` `T0` `/api/quote` approval permanently burns **`5` of `100`** autonomous OWC ticks on slot `128` (**`20` live runs max** before `T3` escalation). Keep all rehearsals on `./scripts/berlin_demo.sh --sim`.
5. **Verify physical `KILL_SWITCH` override & record silicon evidence:**
   - Flip the red `PC8` toggle **open** (`KILL_SWITCH`), re-run `ping --usb /dev/ttyACM0` (expect `armed=false`) and confirm a challenge returns an unsigned fail-closed `KILL_SWITCH` block.
   - Record all observed `LIVE ON SILICON` outputs (serial banner, `ping`, `berlin_demo.sh --usb`, `verify-log`, and `KILL_SWITCH` test) in [docs/LAB_LOG.md](docs/LAB_LOG.md) and update [docs/CONTEXT.md](docs/CONTEXT.md).

---

# Appendix A: Canonical Project Context (`docs/CONTEXT.md`)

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
- **`OUT OF SCOPE UNTIL GATE PASSES` (Sprint 2 / Parked):** `ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, and `Path B GPIO-HIL`. See [Owned Hardware Inventory & Pin Reserve](docs/HARDWARE_PINOUT.md#owned-hardware-inventory--pin-reserve-sprint-2-parked).

## Live Status (2026-12-09 — Full 830-pt Breadboard OLED Verified + HAL Startup Race Fixed)

- **`LIVE ON SILICON` (verified on physical Dabao):**
  - **Step 1 PASS:** CrossBar Dabao (`HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) verified live over USB-C.
  - **Step 2 PASSED (2026-12-07 isolated & 2026-12-08 unified breadboard):** 2.42" yellow **JOY-IT `COM-OLED2.42`** (SSD1309, 4-wire SPI2 on `PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST + `3.3V`/`GND`) verified live on both the isolated setup and the full 830-point breadboard (`SIGNET OLED-SMOKE: SSD1309 SPI2 LIVE` over `/dev/ttyACM0`; `loader.uf2` + `xous.uf2` + `apps.uf2` matched).
- **`PENDING ON SILICON` (wired on breadboard, awaiting HAL-race-fixed flash):**
  - **Steps 3–4 pinouts LOCKED (2026-12-08):** `BTN_OK` `PC7`, `BTN_DENY` `PB1`, `PIEZO` `PB2`; `ENC_A` `PC10`/`BIO26`, `ENC_B` `PC9`/`BIO25`, `KILL_SWITCH` `PC8`. Cross-checked against `_refs/dabao` pin CSV and `_refs/xous-core` HAL reservations with zero OLED/reserved-pin conflicts. [Canonical wiring tables](docs/HARDWARE_PINOUT.md#5-locked-step-3-wiring-table-btn_ok-btn_deny-piezo)
  - **Step 5 USB-C integration:** Live `/dev/ttyACM0` `signet --hw-all` approval & `verify-log` tamper check.
- **`COMPILED / SIMULATED` (host, RTL, and `--build-only` firmware):**
  - **References (`_refs/`, gitignored):** Cloned `xous-core` (with tags), `bio-sim`, `dabao`, and `devcon8`.
  - **Protocol (`crates/signet-proto`):** `#![no_std]` + `alloc`; passes all 12 golden-vector tests + `riscv32imac-unknown-none-elf` check. [Protocol](docs/PROTOCOL.md)
  - **Host proxy (`crates/host-proxy`):** Passes **38 workspace tests** (`1` host unit + `25` host integration including `9` Linux PTY USB-CDC loopback tests + `12` protocol), `clippy -D warnings`, and `rustfmt`. Real Unix/Linux `UsbSerialTransport` (`termios` + `poll` + 3s heartbeat) wired into `signet-proxy ping --usb`, `hook-claude --usb`, and `demo-x402 --usb`. [Lab log](docs/LAB_LOG.md)
  - **BIO (`bio/quad_encoder/`):** Verilator loaded 69 words from the 274-byte quadrature binary. Both the saved 34,000-cycle run with adversarial two-bit jumps and the `debounce_samples = 1` rerun produced RX FIFO0 values `[+1, +1, -1]`. [Simulation proof](docs/bio_sim_proof.txt)
  - **Xous Dabao firmware (`dabao-app/`):** Shared `signet-oled` SPI2 driver + `wait_for_hal()` blocking startup barrier (fixes upstream `Hal::new()` non-blocking `ServerNotFound` boot race caught by Codex `gpt-6.1-sol` audit), OLED-enabled `buttons-piezo-smoke` (Step 3), `encoder-switch-smoke` (Step 4), guided all-in-one `bench-all-smoke` (Steps 3+4), and `signet-vault` (`hw-oled` & `hw-controls`). All 5 UF2 targets compile with 0 Signet warnings via `./scripts/flash_dabao.sh <target> --build-only`. Upstream Dabao `keystore` needs a Sprint 1b/2 caller gate and connection-limit patch for strict per-process key isolation. [Threat model](docs/THREAT_MODEL.md#trust-boundaries)
  - **Bench tooling & runbooks:** Safe flasher [flash_dabao.sh](scripts/flash_dabao.sh), serial reader [serial_peek.py](scripts/serial_peek.py), live-USB Claude hook template [claude-settings.usb.example.json](docs/claude-settings.usb.example.json), regenerated 4200×3100 annotated wiring guides in [hardware_photos/](docs/hardware_photos/) (`step2-oled-spi-wiring.png`, `step3-buttons-piezo-wiring.png`, `step4-encoder-killswitch-wiring.png`), and updated runbook [.agents/skills/signet-dabao-bringup/SKILL.md](.agents/skills/signet-dabao-bringup/SKILL.md).

## Locked Pre-Berlin Sprint Order (Before Thu Dec 10 AM)

- **Step 2 (PASSED — `LIVE ON SILICON` 2026-12-07 & 2026-12-08):** OLED SPI2 animated splash + wave (`COM-OLED2.42` + `dabao-app/oled-smoke`) confirmed live on the full 830-point breadboard.
- **Steps 3 & 4 (LOCKED PINOUT, WIRED ON UNIFIED BREADBOARD — READY FOR HAL-FIXED FLASH):** Run the guided all-in-one `./scripts/flash_dabao.sh bench-all-smoke` wizard + physical `PROG` + `python3 scripts/serial_peek.py --seconds 45` to clear `OK`, `OK HOLD`, `DENY`, piezo chimes, red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 CW/CCW detents. Fall back to isolated `buttons-piezo-smoke` or `encoder-switch-smoke` if debugging a single subsystem.
- **Step 5 (NEXT — SPRINT 1 GATE COMPLETION):** Flash `./scripts/flash_dabao.sh signet --hw-all`, verify `signet-proxy ping --usb /dev/ttyACM0`, run end-to-end `hook-claude --usb` (see [claude-settings.usb.example.json](docs/claude-settings.usb.example.json)) and `demo-x402 --usb`, and run `signet-proxy verify-log` (plus a 1-byte tamper negative check). Sprint 2 items remain parked until this gate passes. [Wiring & bring-up reference](docs/HARDWARE_PINOUT.md#monday-bring-up)

## Hardware OWC Demo Budget & Rehearsal Rules

- **Verified OWC slot & spend math (`dabao-app/signet-vault/src/main.rs`, `crates/signet-proto/src/policy.rs`, `_refs/xous-core`):**
  - `SIGNET_SPEND_OWC_OFFSET = bao1x_api::APP_OWC_BEGIN` (`128`), inside the 128 application OWC slots (`128..=255`; `MAX_ONEWAY_COUNTERS = 256`; bootloader/Xous system slots occupy `0..=127`).
  - `OWC_QUANTUM_MICRO_USDC = 10_000` (`$0.01` USDC per tick), `DEFAULT_MAX_PER_CALL_MICRO_USDC = 100_000` (`$0.10`), and `DEFAULT_MAX_CUMULATIVE_MICRO_USDC = 1_000_000` (`$1.00`).
  - Autonomous `T0` cumulative ceiling = `1_000_000` micro-USDC = `$1.00` = **`100` OWC ticks** = at most **20** live `$0.05` `demo-x402` `/api/quote` approvals (`5` ticks each). Starting on call **#21**, `projected > max_cumulative_micro_usdc` escalates **every subsequent payment to `T3`** (`EscalationReason::CumulativeQuotaExceeded`).
- **Physical hardware slot width, endurance & bounds checks:**
  - Each hardware OWC slot is a 256-bit (`32`-byte) RRAM line (`ONEWAY_LEN = 32`, `COUNTER_STRIDE_U32 = 8`) exposed as a `u32` monotonic counter with a physical RRAM wear-out ceiling of **`ONEWAY_MAX_VALUE = 10_000` ticks** (`_refs/xous-core/libs/bao1x-hal/src/acram.rs:28`).
  - Upstream `keystore` (`services/keystore/src/platform/baosec/server.rs:130-164`) validates `OWC_MAGIC_INC`/`OWC_MAGIC_GET`, checks `offset < MAX_ONEWAY_COUNTERS` (`256`), and rejects `offset < APP_OWC_BEGIN` (`128`) with `OneWayErr::OutOfBounds` when `owc-inc` is disabled. `OneWayCounter::inc()` (`acram.rs:173-191`) performs a readback check (`ending_value != starting_value + 1` after `cache_flush()`) and returns `Err(OneWayErr::IncFail)` on wear-out/write failure, but does **not** pre-check `ONEWAY_MAX_VALUE` before writing.
  - `signet-vault` enforces `MAX_OWC_TICKS = 10_000` (compile-time asserted equal to `ONEWAY_MAX_VALUE` under `hw-controls`, and `SIGNET_SPEND_OWC_OFFSET` asserted within `APP_OWC_BEGIN..MAX_ONEWAY_COUNTERS`) via a `get_owc` + `checked_add` pre-check before entering the hardware `inc_owc` loop. On any OWC read error, wear-limit overflow, or mid-loop increment failure, `signet-vault` calls `resync_after_commit_failure()`, latches `counter_faulted = true`, returns an unsigned `Decision::Deny`, and blocks all subsequent approvals until vault restart.
- **Safe demo-rehearsal rules (mandatory):**
  - **ALWAYS** run `./scripts/berlin_demo.sh --sim` for rehearsals, prompt iteration, and CI (`MockTuiTransport`, zero hardware ticks burned).
  - **NEVER** loop live `T0` payments against Dabao silicon (`HMV91R`): every live `$0.05` `T0` approval permanently burns **5** irreversible hardware OWC ticks on slot `128`, and manually approving a `$45.00` `T3` trap would permanently burn **4,500** ticks (45% of slot `128`'s RRAM endurance). Reserve `./scripts/berlin_demo.sh --usb /dev/ttyACM0` for Step 5 gate verification and final Berlin live checks.

---

# Appendix B: Latest Lab Log Entry (`docs/LAB_LOG.md`)


---

# Appendix C: Recent Git History (`git log -n 12 --stat`)

```text
commit b1c5a8f7c35833eb6237e8c10e48297b39ed63e7
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Wed Dec 9 01:45:50 2026 +0100

    feat(demo,vault): add offline Berlin demo harness, --sim-key-file, and OWC wear-limit guard

 crates/host-proxy/src/main.rs         |  45 +++-
 crates/host-proxy/tests/end_to_end.rs | 141 +++++++++++
 dabao-app/signet-vault/src/main.rs    |  70 +++++-
 docs/CONTEXT.md                       |  16 +-
 scripts/berlin_demo.sh                | 446 ++++++++++++++++++++++++++++++++++
 5 files changed, 702 insertions(+), 16 deletions(-)

commit fd8c45927665edfc1fa3b56d1262a83db6c004fb
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Wed Dec 9 01:33:41 2026 +0100

    test(crypto): add independent pure-Python EIP-3009 and receipt verifier with 9 negative proofs

 docs/crypto_verify_proof.txt         | 100 ++++
 scripts/verify_crypto_independent.py | 957 +++++++++++++++++++++++++++++++++++
 2 files changed, 1057 insertions(+)

commit 49d549cf1c7051b17d095a991277b56a98bfc0c7
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Wed Dec 9 01:23:45 2026 +0100

    docs: lock Sprint 1 stage gate, anti-drift rules, pin reserve, and USB Claude hook template

 .gitignore                            |  1 +
 AGENTS.md                             |  8 ++--
 dabao-app/README.md                   |  4 +-
 docs/ADR.md                           |  2 +-
 docs/CONTEXT.md                       | 34 +++++++++++------
 docs/HARDWARE_PINOUT.md               | 69 ++++++++++++++++++++++++-----------
 docs/LAB_LOG.md                       | 15 ++++++--
 docs/PROTOCOL.md                      |  2 +-
 docs/SESSION_DIGEST.md                |  7 ++--
 docs/THREAT_MODEL.md                  |  4 +-
 docs/claude-settings.usb.example.json | 15 ++++++++
 11 files changed, 111 insertions(+), 50 deletions(-)

commit 53a51e99fcc0d1899bf1dd5c236803e96bfff7c2
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Wed Dec 9 01:15:02 2026 +0100

    chore: persist HAL startup race fix, bench-all-smoke, and locked Steps 3-4 docs

 .agents/skills/signet-dabao-bringup/SKILL.md       |  15 +-
 AGENTS.md                                          |   5 +-
 dabao-app/README.md                                |  13 +-
 dabao-app/bench-all-smoke/Cargo.toml               |  21 ++
 dabao-app/bench-all-smoke/src/main.rs              | 304 +++++++++++++++++++++
 dabao-app/buttons-piezo-smoke/Cargo.toml           |   1 +
 dabao-app/buttons-piezo-smoke/src/controls.rs      |  34 ++-
 dabao-app/buttons-piezo-smoke/src/main.rs          | 107 ++++++--
 dabao-app/encoder-switch-smoke/Cargo.toml          |   1 +
 dabao-app/encoder-switch-smoke/src/controls.rs     |  19 +-
 dabao-app/encoder-switch-smoke/src/main.rs         | 101 ++++++-
 dabao-app/encoder-switch-smoke/src/state.rs        |  88 ++++++
 dabao-app/oled-smoke/src/main.rs                   |   1 +
 dabao-app/signet-oled/Cargo.toml                   |   1 +
 dabao-app/signet-oled/src/lib.rs                   |  13 +
 dabao-app/signet-vault/src/hardware.rs             |   5 +-
 docs/CONTEXT.md                                    |  18 +-
 docs/HARDWARE_PINOUT.md                            |  67 +++--
 docs/LAB_LOG.md                                    |  32 ++-
 docs/SESSION_DIGEST.md                             |  12 +-
 .../hardware_photos/step3-buttons-piezo-wiring.png | Bin 783820 -> 3351599 bytes
 .../step4-encoder-killswitch-wiring.png            | Bin 0 -> 3310788 bytes
 .../step4-encoder-switch-wiring.png                | Bin 781555 -> 0 bytes
 scripts/flash_dabao.sh                             |   8 +-
 24 files changed, 774 insertions(+), 92 deletions(-)

commit 03a832153d43e8803289c1be7e21515f5824f3f1
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Mon Dec 7 22:52:07 2026 +0100

    Implement USB-CDC transport, Step 3-5 Dabao firmware, wiring guides, and bring-up runbook

 .agents/skills/signet-dabao-bringup/SKILL.md       |  35 ++
 .gitignore                                         |   2 +
 AGENTS.md                                          |   5 +-
 Cargo.lock                                         |   1 +
 crates/host-proxy/Cargo.toml                       |   1 +
 crates/host-proxy/src/main.rs                      |  78 +++-
 crates/host-proxy/src/transport.rs                 | 241 ++++++++++-
 crates/host-proxy/tests/end_to_end.rs              | 445 +++++++++++++++++++
 dabao-app/README.md                                |  59 ++-
 dabao-app/buttons-piezo-smoke/Cargo.toml           |  19 +
 dabao-app/buttons-piezo-smoke/src/button_state.rs  |  98 +++++
 dabao-app/buttons-piezo-smoke/src/controls.rs      | 119 +++++
 dabao-app/buttons-piezo-smoke/src/main.rs          |  53 +++
 dabao-app/encoder-switch-smoke/Cargo.toml          |  20 +
 dabao-app/encoder-switch-smoke/src/controls.rs     | 104 +++++
 dabao-app/encoder-switch-smoke/src/main.rs         |  50 +++
 dabao-app/oled-smoke/Cargo.toml                    |   4 +-
 dabao-app/oled-smoke/src/main.rs                   | 339 +--------------
 dabao-app/oled-smoke/src/usb_log.rs                |  22 +
 dabao-app/signet-oled/Cargo.toml                   |  14 +
 dabao-app/signet-oled/src/lib.rs                   | 482 +++++++++++++++++++++
 dabao-app/signet-vault/Cargo.toml                  |   6 +-
 dabao-app/signet-vault/src/hardware.rs             | 269 ++++++++++++
 dabao-app/signet-vault/src/main.rs                 | 111 ++++-
 docs/CONTEXT.md                                    |  21 +-
 docs/HARDWARE_PINOUT.md                            |  20 +-
 docs/LAB_LOG.md                                    |  19 +
 docs/PROTOCOL.md                                   |   6 +-
 docs/SESSION_DIGEST.md                             |  26 +-
 .../hardware_photos/step3-buttons-piezo-wiring.png | Bin 0 -> 783820 bytes
 .../step4-encoder-switch-wiring.png                | Bin 0 -> 781555 bytes
 scripts/flash_dabao.sh                             | 155 +++++++
 32 files changed, 2383 insertions(+), 441 deletions(-)

commit 550c77e6726eb5119d77a0dda08b02a54fb51810
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Mon Dec 7 22:31:08 2026 +0100

    Verify Step 2 SSD1309 SPI2 OLED smoke test + animation and add serial_peek helper

 dabao-app/oled-smoke/Cargo.toml  |  25 +++
 dabao-app/oled-smoke/src/main.rs | 426 +++++++++++++++++++++++++++++++++++++++
 docs/CONTEXT.md                  |  19 +-
 docs/LAB_LOG.md                  |   8 +-
 scripts/serial_peek.py           |  95 +++++++++
 5 files changed, 564 insertions(+), 9 deletions(-)

commit 37494aef93360496c0ee5951631c4b0bfdf4b5cc
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Mon Dec 7 14:53:03 2026 +0100

    Build Signet foundation, BIO RTL encoder, Dabao apps, and Screen #1 SPI pinout

 .gitignore                                      |   11 +
 AGENTS.md                                       |   31 +
 Cargo.lock                                      | 1112 +++++++++++++++++++++++
 Cargo.toml                                      |   15 +
 bio/quad_encoder/README.md                      |   25 +
 bio/quad_encoder/main.c                         |  109 +++
 bio/quad_encoder/quad_encoder.bin               |  Bin 0 -> 274 bytes
 bio/quad_encoder/quad_encoder.jsonc             |  115 +++
 bio/quad_encoder/quad_encoder.rs                |  171 ++++
 crates/host-proxy/Cargo.toml                    |   22 +
 crates/host-proxy/src/audit.rs                  |  403 ++++++++
 crates/host-proxy/src/claude_hook.rs            |  384 ++++++++
 crates/host-proxy/src/crypto.rs                 |  116 +++
 crates/host-proxy/src/lib.rs                    |    5 +
 crates/host-proxy/src/main.rs                   |  343 +++++++
 crates/host-proxy/src/transport.rs              |  613 +++++++++++++
 crates/host-proxy/src/x402.rs                   |  500 ++++++++++
 crates/host-proxy/tests/end_to_end.rs           |  820 +++++++++++++++++
 crates/signet-proto/Cargo.toml                  |   17 +
 crates/signet-proto/src/eip3009.rs              |   84 ++
 crates/signet-proto/src/friction.rs             |  259 ++++++
 crates/signet-proto/src/lib.rs                  |   34 +
 crates/signet-proto/src/policy.rs               |  328 +++++++
 crates/signet-proto/src/types.rs                |  298 ++++++
 crates/signet-proto/tests/golden_vectors.rs     |  577 ++++++++++++
 dabao-app/README.md                             |   39 +
 dabao-app/signet-comms/Cargo.toml               |   27 +
 dabao-app/signet-comms/src/main.rs              |  160 ++++
 dabao-app/signet-ipc/Cargo.toml                 |   10 +
 dabao-app/signet-ipc/src/lib.rs                 |   60 ++
 dabao-app/signet-vault/Cargo.toml               |   33 +
 dabao-app/signet-vault/src/main.rs              |  457 ++++++++++
 docs/ADR.md                                     |   29 +
 docs/CONTEXT.md                                 |   26 +
 docs/HARDWARE_PINOUT.md                         |   82 ++
 docs/LAB_LOG.md                                 |   32 +
 docs/PROTOCOL.md                                |   92 ++
 docs/ROADMAP.md                                 |   13 +
 docs/SESSION_DIGEST.md                          |   26 +
 docs/THREAT_MODEL.md                            |   32 +
 docs/bio_sim_proof.txt                          |   22 +
 docs/claude-settings.local.json                 |   15 +
 docs/hardware_photos/com-oled2.42-backplate.jpg |  Bin 0 -> 625497 bytes
 docs/hardware_photos/dabao-board-top.jpg        |  Bin 0 -> 631156 bytes
 docs/hardware_photos/step2-oled-spi-wiring.png  |  Bin 0 -> 1557233 bytes
 45 files changed, 7547 insertions(+)

commit 112d6d0656ad4f7fd303514709923d44112e3946
Author: epicexcelsior <epicexcelsior@gmail.com>
Date:   Sun Dec 6 16:11:53 2026 +0100

    Initial commit
```
