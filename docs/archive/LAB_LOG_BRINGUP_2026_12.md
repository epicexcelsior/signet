# December 2026 bring-up evidence (historical)

Dated observations below preserve the original commands, outcomes and headings. Pending items and plans describe their date, not current status; use [current context](../CONTEXT.md). The public disposable notification topic URL is omitted.

# Signet Lab Log

> **Evidence Split Rule (Mandatory per [AGENTS.md](../../AGENTS.md#4-engineering-quality--scope-hygiene)):** Every entry must explicitly separate **`LIVE ON SILICON`** observations (physical Dabao hardware over USB-C / OLED / GPIO / BIO) from **`COMPILED / SIMULATED`** checks (host unit/integration tests, PTY loopback, Verilator RTL, `--build-only` UF2 builds) and list unrun hardware checks as **`PENDING ON SILICON`**.

## 2026-12-06 — Pre-Hardware Foundation, Host Proxy & Silicon Prep Session
- **Hardware connected:** None (pre-wiring software, protocol, simulator, and silicon-prep build).
- **References cloned (`_refs/`, gitignored):**
  - `betrusted-io/xous-core` (with git tags; commit `96ea021`)
  - `baochip/bio-sim` (unmodified `bio_bdma` ASIC RTL + Verilator harness)
  - `baochip/dabao` (`dabao_v3c` pinout CSV, KiCad schematics, `baochip0-es.STEP` & `dabao_v3c_step.zip`)
  - `btchip/devcon8` (Devcon 8 Dabao workshop slides & Universal Signer slot references)
- **Locked hardware safety & pinout decisions:**
  - Strict 3.3V logic only; reserved pins locked (`PB13`/`PB14` UART2 console, `PC13` USB SE0/boot, `PB11`/`PB12` I2C0, `PB4`).
  - ALPS rotary encoder confirmed as 360-deg mechanical quadrature encoder; decoded on BIO Core 0.
  - Display & peripheral GPIOs kept `TBD` pending user backplate photo (2.42" SSD1309 OLED vs. 1.8" RB-TFT1.8-T).
- **Reference Xous build:** `RUSTUP_TOOLCHAIN=1.100.1 cargo xtask dabao dabao-console --no-timestamp` passed during the prep session. The reference build artifacts were present at review (`loader.uf2` 237K, `xous.uf2` 2.3M, `apps.uf2` 594K). This is the `dabao-console` image. The separate Signet detached applications remain a bring-up item.

## 2026-12-06 — Six-agent audit and Wave 1/Wave 2 fixes

The six-agent Codex (`gpt-6.2-sol`) audit led to a hardened v1 receipt contract, recoverable x402 authorization signatures, signer and request binding, audit checkpoints, relative TTL validation, sequential T3 review, domain-bound allowlisting, and safer OWC approval ordering. The review also exposed the upstream Dabao keystore access-control gap and distinguished the hardware approval target from simulator behavior. [Protocol](../PROTOCOL.md), [Threat model](../THREAT_MODEL.md)

- `cargo test -p signet-proto --locked` passed all 12 golden-vector tests.
- `cargo check -p signet-proto --locked --no-default-features --features alloc` passed.
- `cargo test --workspace --locked` passed 28 tests (12 protocol, 15 host integration, and 1 host unit). `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo fmt --all -- --check` passed.
- **Detached Signet Xous build:** Verified `cargo +1.100.1 xtask dabao signet-comms signet-vault --no-timestamp` compiles both MMU-isolated processes into `loader.uf2`, `xous.uf2`, and `apps.uf2` (on-board USB/GPIO/TRNG/OWC testing pending hardware).
- The `demo-x402` smoke run returned HTTP 200/T0 ALLOW for the quote and HTTP 402/T3 DENY for the trap. `verify-log` verified both rows against the signer pin, head, and minimum count, and rejected a higher minimum. All four protocol examples round-tripped through the host NDJSON codec.
- **BIO Verilator:** Reproduced the saved `debounce_samples = 4` run with a 700 MHz fabric clock and 10 MHz sampling quantum. The simulator loaded the 274-byte binary as 69 words after zero padding to a word boundary. After 34,000 cycles, including adversarial `11 → 00` two-bit jumps, RX FIFO0 drained exactly `[0x00000001, 0x00000001, 0xffffffff]` (`[+1, +1, -1]`). In a temporary copy of the same config, changing the TX FIFO0 initialization words from `[26, 25, 4]` to `[26, 25, 1]` reproduced the same 69-word load, 34,000 cycles, and three FIFO results. The second run exercises the two-bit transition rejection with single-sample acceptance. [Saved four-sample run](../evidence/bio_sim_proof.txt), [Test configuration](../../bio/quad_encoder/quad_encoder.jsonc)

## 2026-12-07 — First Live Hardware Bring-Up (Step 0 & Step 1 Complete)

- **Live Dabao verified (Step 1 PASS):** Plugged in bare CrossBar Dabao (`SN: HMV91R`, Stepping `A0`) over USB-C. Confirmed `1d50:6196` `boot1` (`v0.10.0-61-g5397e1b48`) mounts `/run/media/epic/BAOCHIP` and responds to `audit` on `/dev/ttyACM0`. Booted installed factory Xous `dabao-console` (`1d50:6197`), verified `/dev/ttyACM0` responds with `Commands: echo, ver, i2cdetect, test, ws2812, touch, bio`.
- **Screen #1 backplate verified & locked (Step 0 PASS):** Inspected user photo of `JOY-IT COM-OLED2.42` (`OEL1M0268FPC-C1-E`, SSD1309 128×64). Confirmed `R19(0)` (`102`) and `R21(0)` (`102`) are populated (`BS1=0, BS2=0` = **4-wire SPI**, 3.3V native). Locked 7-wire `SPI2` pinout (`PC0` SCLK, `PC1` MOSI, `PC2` DC/`A0`, `PC3` CS, `PC12` RST, `3.3V`, `GND` Pin 13) matching `bao1x-hal::board::baosec::setup_display_pins`.
- **Saved visual documentation:** Stored raw hardware photos and generated annotated 7-wire visual wiring guide in `docs/hardware_photos/` (`com-oled2.42-backplate.jpg`, `dabao-board-top.jpg`, `step2-oled-spi-wiring.png`).
- **Step 2 PASS (2026-12-07 22:11 CET) — Screen #1 OLED SPI2 Banner Live:**
  - Soldered 2.54 mm pin headers and wired all 7 SPI2 lines per `step2-oled-spi-wiring.png` (buttons, encoder, and stop switch kept off-board).
  - Built isolated Xous detached app `dabao-app/oled-smoke` via `cargo +1.100.1 xtask dabao oled-smoke --no-timestamp` (`loader.uf2` 237K, `xous.uf2` 2.3M, `apps.uf2` 242K).
  - Flashed all three matched UF2 images to `/run/media/epic/BAOCHIP`, ran `sync`, and cleanly unmounted `/dev/sda1` via `udisksctl unmount` before pressing `PROG`.
  - **Result:** First-try PASS — yellow 2.42" `COM-OLED2.42` OLED lit up cleanly displaying `SIGNET DABAO / SSD1309 SPI2 OK / 3.3V STEP 2 PASS` + live 1 Hz alternating checkerboard bar. Added `scripts/serial_peek.py` for 5-second `/dev/ttyACM0` telemetry capture.
  - **Future flashes:** Loader and kernel are now matched on Dabao — subsequent Step 3–5 iterations only need `apps.uf2`.
- **Locked pre-Berlin sprint plan:** Step 3 (Tue AM: OK/DENY buttons + piezo isolated) -> Step 4 (Tue PM: ALPS encoder on BIO Core 0 + red toggle stop switch) -> Step 5 (Wed: end-to-end `host-proxy` <-> Dabao over `/dev/ttyACM0`).

## 2026-12-07 Night — Overnight Steps 3–5 Software, Firmware & Diagrams Pass
- **Animated Step 2 OLED upgrade (verified live on Dabao):** Added animated `SIGNET` shield boot splash + ~14 FPS equalizer wave animation to `dabao-app/oled-smoke` and verified on live hardware (`550c77e`).
- **Real Linux `UsbSerialTransport` (`crates/host-proxy/`):** Replaced fail-closed stub with raw Unix `termios` (115200 8N1) + `poll(2)` deadline-enforced NDJSON framing (`libc`), `TCIFLUSH` stale-byte drain, 3-second `Ping`/`Pong` heartbeat check on the same descriptor before `Challenge`, `signet-proxy ping --usb <path>`, and `--usb`/`--expected-pubkey` flags on `hook-claude` and `demo-x402`.
  - **Verification:** `cargo test --workspace` passed **37/37** tests (`1` host unit + `24` host integration including `9` Linux PTY loopback tests + `12` protocol golden-vector tests); `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, and `cargo check -p signet-proto --no-default-features --features alloc --target riscv32imac-unknown-none-elf` all passed.
- **Shared OLED library, Step 3/4 smoke apps, and `signet-vault` live hardware wiring (`dabao-app/`):**
  - Extracted zero-warning `dabao-app/signet-oled` (`Ssd1309` SPI2 driver + idle/challenge/result renderers) and refactored `oled-smoke`.
  - Added isolated `dabao-app/buttons-piezo-smoke` (`PC7` OK, `PB1` DENY, `PB2` piezo; `2/2` hosted `button_state` unit tests PASS).
  - Added isolated `dabao-app/encoder-switch-smoke` (`PC10`/`BIO26` + `PC9`/`BIO25` on BIO Core 0 @ 20 kHz with `debounce_samples = 16`, `PC8` fail-closed stop-switch).
  - Wired `hw-oled` and `hw-controls` features into `dabao-app/signet-vault` (`3/3` hosted unit tests PASS) and fixed interactive T1–T3 physical review deadlines so entry & T0 remain gated by the 3-second host heartbeat while interactive human review runs up to `req.ttl_ms` with continuous stop-switch polling.
  - **Compile verification via `./scripts/flash_dabao.sh <target> --build-only` (`cargo +1.100.1`, 0 Signet warnings, `_refs/xous-core` left clean):**
    - `oled-smoke`: `apps.uf2` `242K` (`loader.uf2` `237K`, `xous.uf2` `2.3M`)
    - `buttons-piezo-smoke`: `apps.uf2` `226K`
    - `encoder-switch-smoke`: `apps.uf2` `274K`
    - `signet --hw-all` (`signet-comms` + `signet-vault` with `hw-oled` & `hw-controls`): `apps.uf2` `1.2M`
- **Visual wiring guides, flash helper & project skill:**
  - Generated and visually verified annotated photo diagrams `docs/hardware_photos/step3-buttons-piezo-wiring.png` and `docs/hardware_photos/step4-encoder-killswitch-wiring.png` (current Step 4 filename).
  - Added `scripts/flash_dabao.sh` (`bash -n` PASS) and project-local runbook skill `.agents/skills/signet-dabao-bringup/SKILL.md`. Updated `AGENTS.md`, `docs/HARDWARE_PINOUT.md`, `docs/PROTOCOL.md`, and `docs/CONTEXT.md`.
- **Remaining physical verification:** Step 3 buttons/piezo bench run, Step 4 ALPS encoder + stop-switch bench run, and Step 5 live `/dev/ttyACM0` end-to-end `signet-proxy` <-> Dabao approval & tamper-proof audit verification.

## 2026-12-08 — Bench Prep: Step 2 PASSED, Steps 3–4 Pinouts LOCKED

- **Step 2 PASSED on real silicon:** The 2026-12-07 live OLED splash + wave result remains the baseline; keep its verified SPI2 wiring connected for Step 3 and Step 4 display feedback.
- **Step 3 & Step 4 pinouts locked:** Cross-checked `_refs/dabao/docs/pinout/pins.csv` (`f1957a9`) and `_refs/xous-core/libs/bao1x-hal/src/board/dabao.rs` (`96ea0219`); no conflicts with the locked OLED or reserved signals. [Canonical wiring and pre-power checks](../HARDWARE_PINOUT.md#5-locked-step-3-wiring-table-btn_ok-btn_deny-piezo)
- **Visual wiring guides refreshed:** `step3-buttons-piezo-wiring.png` and `step4-encoder-killswitch-wiring.png`; all documentation uses the current Step 4 filename.
- **Smoke tests upgraded with live OLED feedback:** `buttons-piezo-smoke` displays live OK/DENY presses and plays confirm/danger piezo chimes; `encoder-switch-smoke` displays BIO `+1`/`−1` scrolling and an instant `KILL_SWITCH` lock when the red toggle opens. Use `python3 scripts/serial_peek.py --seconds 10` for serial corroboration.
- **Documentation verification:** CSV assertions passed for all 14 allocation rows and all 7 Step 3/4 wiring rows (pin/BIO/alternate functions, ground returns, and zero signal conflicts). HAL checks confirmed `PC13` USB SE0/boot, `PB13`/`PB14` UART2 (`AF1`), and `PB11`/`PB12` I2C0 (`AF1`). The stale filename/candidate-label scan found zero matches; `git diff --check` passed. Step 3/4 physical verification and Step 5 integration remain pending.

## 2026-12-08 Night / 2026-12-09 00:55 CET — Breadboard Bring-Up Debugging, HAL Startup Race Fix & Wrap-Up

### `LIVE ON SILICON`
- **Full 830-point breadboard photo audit & OLED live re-verification:**
  - Photo inspection caught two breadboard wiring bugs: (1) OLED header wires bunched on Pins 5–8 leaving Pins 1 (`VSS`), 2 (`VDD`), and 4 (`A0`) disconnected, and (2) peripheral ground wires on the bottom blue `−` rail had no jumper tying any Dabao `GND` pin to that rail.
  - After fixing the OLED header and ground jumper, `oled-smoke` (`--full`) passed live on the full 830-point breadboard (`1d50:6197` + animated OLED + `SIGNET OLED-SMOKE: SSD1309 SPI2 LIVE frame=700` over `/dev/ttyACM0`).

### `COMPILED / SIMULATED`
- **Root-cause audit & fix for silent detached-app startup failure (Codex `gpt-6.1-sol` `xhigh`):**
  - Identified upstream Xous startup race: `Hal::new()` (`_refs/xous-core/services/bao1x-hal-service/src/lib.rs:84`), `IoxHal::new()`, `UdmaGlobal::new()`, and `ClockManager::new()` call non-blocking `XousNames::request_connection(SERVER_NAME_BAO1X_HAL)`, panicking with `ServerNotFound` when a detached app starts before PID 7 (`bao1x-hal-service`) registers its name (while `usb-bao1x` PID 6 still enumerates `1d50:6197`).
  - Added `signet_oled::wait_for_hal()` (`request_connection_blocking(SERVER_NAME_BAO1X_HAL)`) and wired it before `Hal::new()` / `Ssd1309::init()` in all 5 Dabao apps (`oled-smoke`, `buttons-piezo-smoke`, `encoder-switch-smoke`, `bench-all-smoke`, and `signet-vault`).
  - Added guided all-in-one OLED checklist app `dabao-app/bench-all-smoke` (initializes OLED first with `1/4`..`4/4` init stages + 1 Hz USB-CDC heartbeat + 5-step interactive checklist), plus 1 Hz diagnostic heartbeats & 200 ms OLED boot settle delays in `buttons-piezo-smoke` and `encoder-switch-smoke`.
  - Recorded verified boot1 USB (`PROG` button vs. 20 ms serial `boot`), HAL startup race, and breadboard observability lessons in `.agents/skills/signet-dabao-bringup/SKILL.md` and `AGENTS.md`.
- **Wrap-up host & firmware build verification (all PASS, 0 Signet warnings, `_refs/xous-core` clean):**
  - `cargo test --workspace`: **37/37 PASS** (`1` host unit + `24` host integration incl. `9` USB PTY loopback + `12` protocol golden-vector).
  - Hosted smoke unit tests: `button_state` **2/2 PASS**, `encoder-switch-smoke/src/state.rs` **3/3 PASS**.
  - `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `rustfmt --edition 2021 --check` on all changed `dabao-app/` files, `bash -n scripts/flash_dabao.sh`, and `python3 -m py_compile scripts/serial_peek.py`: all **PASS**.
  - Sequential `--build-only` UF2 builds (`cargo +1.100.1`, 0 Signet warnings):
    - `oled-smoke`: `apps.uf2` `255,488 B`
    - `buttons-piezo-smoke`: `apps.uf2` `255,488 B`
    - `encoder-switch-smoke`: `apps.uf2` `312,832 B`
    - `signet --hw-all`: `apps.uf2` `1,189,376 B`
    - `bench-all-smoke` *(staged last)*: `apps.uf2` `321,024 B`

### `PENDING ON SILICON` (Sprint 1 Active Stage Gate)
- Live hardware execution of the HAL-race-fixed `bench-all-smoke` on the unified 830-point breadboard (Steps 3+4: `OK`/`OK HOLD`/`DENY`, piezo chimes, fail-closed `PC8` `KILL_SWITCH`/`ARMED`, BIO Core 0 encoder CW/CCW detents).
- Live hardware execution of `signet --hw-all` over `/dev/ttyACM0` (Step 5: `signet-proxy ping --usb`, `hook-claude --usb`, `demo-x402 --usb`, and `verify-log` including 1-byte tamper negative check).
- Sprint 2 / parked items (`ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`) remain gated behind [Active Stage Gate](../CONTEXT.md#active-stage-gate).

## 2026-12-09 — Overnight Sprint 1 Hardening Run (`overnight/sprint1-hardening`)

### `LIVE ON SILICON`
- **None during this overnight run** (CrossBar Dabao `HMV91R` remained unplugged per zero-hardware guardrail; zero USB flashes, zero `/dev/ttyACM0` I/O, and zero hardware OWC ticks consumed). Prior `LIVE ON SILICON` baselines (Step 1 bare Dabao `HMV91R` + Step 2 `COM-OLED2.42` SPI2 on isolated and 830-pt unified breadboard) remain unchanged.

### `COMPILED / SIMULATED`
- **Milestone 1 (`49d549c`) — Stage-Gate Lock, Anti-Drift Rules & USB Hook Template:** Locked the canonical Sprint 1 Active Stage Gate and Sprint 2/parked scope fence across `AGENTS.md`, `docs/CONTEXT.md`, `docs/HARDWARE_PINOUT.md`, `docs/PROTOCOL.md`, `docs/ADR.md`, `docs/THREAT_MODEL.md`, `dabao-app/README.md`, and added `docs/claude-settings.usb.example.json`.
- **Milestone 2 (`fd8c459`) — Independent Pure-Python Cryptographic Proof:** The [verifier transcript](../evidence/crypto_verify_proof.txt) covers `EIP-712` / `EIP-3009` typehashes (32/32B match vs. `crates/signet-proto/src/eip3009.rs`), `SIGNET_RECEIPT_V1` digests, Rust `k256` signatures, the `SIGNET_AUDIT_V2` SHA-256 hash chain, and 9 automated negative tamper/malleability/recovery-parity rejections.
- **Milestone 3 (`b1c5a8f`) — Offline Berlin Demo Harness, `--sim-key-file` & OWC Wear-Limit Guard:** Added `scripts/berlin_demo.sh` (`--sim` / `--usb`), added `--sim-key-file` to `signet-proxy` (sharing one ephemeral simulator signer identity across `hook-claude` and `demo-x402` with negative key-file validation tests), added `MAX_OWC_TICKS = 10_000` (`ONEWAY_MAX_VALUE`) pre-check + compile-time bounds assertions in `dabao-app/signet-vault`, and documented the hardware OWC budget & rehearsal rules in `docs/CONTEXT.md`.
- **Milestone 4 (Submission Polish & Morning Handoff Bundle):** Added read-only upstream keystore audit & Sprint 1b/2 caller-gate plan ([KEYSTORE_ACL_PLAN.md](../../scripts/patches/README.md)), created root landing page ([README.md](../../README.md)), added portable handoff generator ([scripts/handoff.sh](../../scripts/handoff.sh)), and compiled [OVERNIGHT_REPORT.md](../archive/OVERNIGHT_REPORT.md) + `HANDOFF.md`.
- **Full verification suite (all exited `0`, `_refs/xous-core` clean):**
  - `cargo test --workspace`: **38/38 PASS** (`1` host unit + `25` host integration incl. `9` Linux PTY USB-CDC loopback + `12` protocol golden-vector tests).
  - `cargo clippy --workspace --all-targets -- -D warnings`: **PASS** (0 warnings).
  - `cargo fmt --all -- --check`: **PASS**.
  - `python3 -B scripts/verify_crypto_independent.py`: **PASS** (Part 1 golden vectors + Part 2 live Rust `k256` simulator rows + Part 3 `9/9` negative break-it tests).
  - `./scripts/berlin_demo.sh --sim`: **PASS** (blocks `git push --force origin main` T3 DENY with remote SHA unchanged; `/api/quote` HTTP 200 T0 ALLOW + `/api/trap` HTTP 402 T3 DENY; `verify-log` verified 3 rows; 1-byte tampered DB copy rejected with `exit=1`).
  - `./scripts/flash_dabao.sh signet --hw-all --build-only`: **PASS** (`apps.uf2` `1,189,376 B`, `0` Signet warnings, post-Milestone-3 OWC wear-limit guard verified; zero hardware touches).
  - `bash -n scripts/*.sh`: **PASS**.
  - `git -C _refs/xous-core status -sb`: **CLEAN** (`## dev...origin/dev`).

### `PENDING ON SILICON` (Wednesday Morning Active Stage Gate)
- Flash & run `./scripts/flash_dabao.sh bench-all-smoke` on the unified 830-pt breadboard (`OK`, `OK HOLD`, `DENY`, piezo confirm/danger chimes, fail-closed `PC8` red toggle `KILL_SWITCH`/`ARMED`, BIO Core 0 CW/CCW detents).
- Flash & run `./scripts/flash_dabao.sh signet --hw-all` → verify `target/release/signet-proxy ping --usb /dev/ttyACM0` (`armed=true`) → run `./scripts/berlin_demo.sh --usb /dev/ttyACM0` → test physical `PC8` `KILL_SWITCH` override → log `LIVE ON SILICON` results here.

## 2026-12-09 PM — Sprint 1 Full Silicon Gate PASSED (`bench-all-smoke` + `signet --hw-all` over USB-C)

### `LIVE ON SILICON`
- **Steps 3 & 4 (`bench-all-smoke`) PASSED:** All 5 unified breadboard controls verified live on CrossBar Dabao (`HMV91R`) with OLED prompts (`OK` `PC7`, `OK HOLD`, `DENY` `PB1`, piezo `PB2` chimes, fail-closed `PC8` red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 `PC10`/`PC9` CW/CCW detents).
- **Step 5 (`signet --hw-all` + `./scripts/berlin_demo.sh --usb /dev/ttyACM0`) PASSED:**
  - Dabao enumerated as `1d50:6197 OpenMoko, Inc. Dabao` (`/dev/ttyACM0`) and displayed the live `ARMED` OLED screen.
  - Hardware-provisioned secp256k1 compressed public key (Baochip-1x TRNG → RRAM keystore slot `140`): `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b`.
  - Pre-demo ping: `OK: Dabao alive | armed=true | spent=$0.000000 | device_ts_ms=243810`.
  - Full offline Berlin demo passed end-to-end on real silicon (`/tmp/signet-berlin-demo/audit.db`):
    - Row 1: `tool_call`, `T3`, physical `DENY` (`git push --force origin main` blocked; bare Git remote unchanged; `spent=0`).
    - Row 2: `x402_payment`, `T0`, `ALLOW` (`/api/quote` `$0.05` USDC auto-signed with 65-byte / 130-hex-char EIP-3009 secp256k1 signature; hardware RRAM OWC slot `128` permanently incremented `0 -> 5` ticks / `50,000` micro-USDC).
    - Row 3: `x402_payment`, `T3`, physical `DENY` (`/api/trap` `$45.00` USDC rejected; `eip3009_signature=None`; `spent=50,000`).
    - `verify-log` verified all 3 signed hardware receipts + rejected a 1-byte tampered DB copy.
  - Post-demo ping confirmed hardware RRAM OWC persistence: `OK: Dabao alive | armed=true | spent=$0.050000 | device_ts_ms=440066` (`95` ticks / `$0.95` = `19` more `$0.05` T0 runs remaining on slot `128`).
- **Three real-silicon USB/Xous bugs diagnosed and fixed:**
  1. `dabao-app/signet-comms/src/main.rs`: Added blocking `SERVER_NAME_BAO1X_HAL` wait before `Hal::new().set_preemption(true)` (prevents `ServerNotFound` race against PID 7) and switched RX from `serial_wait_binary()` to `serial_wait_ascii(Some('\n'))` so multi-packet NDJSON frames are not stranded in `usb-bao1x::serial_buf`.
  2. `crates/host-proxy/src/transport.rs`: Paced host→Dabao USB-CDC writes in `32`-byte chunks with a `5 ms` inter-chunk gap (`write_all_deadline`), working around upstream `_refs/xous-core/services/usb-bao1x/src/hw.rs:54,333` where a single 64-byte `serial_rx` buffer is overwritten by back-to-back High-Speed bulk OUT packets before `IrqSerialRx` drains it.
  3. Linux xHCI `1d50:6196 -> 1d50:6197` re-enumeration trap: pressing `PROG` boots Xous underneath without always triggering a Linux USB disconnect; issuing a USB port reset (`sudo usbreset 1d50:6196` or probing unmounted `/dev/sda1` via `udisksctl mount -b /dev/sda1`) forces immediate re-enumeration to `1d50:6197`.

### `COMPILED / SIMULATED`
- `cargo test --workspace --locked`: **38/38 PASS** (`1` host unit + `25` host integration incl. `9` Linux PTY USB-CDC loopback + `12` protocol golden vectors).
- `cargo clippy --workspace --all-targets --locked -- -D warnings` & `cargo fmt --all -- --check`: **PASS**.
- `./scripts/flash_dabao.sh signet --hw-all --build-only`: **PASS** (`apps.uf2` `1.2M`, `_refs/xous-core` clean).

### `PENDING ON SILICON`
- Transfer locked circuit from 830-pt breadboard to travel-ready perfboard per [PERFBOARD_GUIDE.md](../PERFBOARD_GUIDE.md) and verify `ping --usb /dev/ttyACM0` post-solder.
- Verify physical `PC8` red-toggle mid-prompt `KILL_SWITCH` override on `signet --hw-all`.

## 2026-12-10 — Berlin Track 1 Milestone 1: isolated host sandbox and gateways

### `COMPILED / SIMULATED`

- Implemented disposable `/tmp` playground reset, an executable sandbox wrapper, bubblewrap kernel isolation, a fixed-policy Unix socket service, immutable-commit Git gating, offline SOL and devnet-USDC Legacy transaction signing with `ed25519-dalek`, and a bidirectional newline-delimited JSON-RPC MCP firewall. All privileged execution requires a pinned, challenge/digest-matched, unexpired ALLOW receipt and durable audit consumption. Unsigned/invalid decisions and transport failures remain blocked and are recorded separately as host observations.
- Real Linux bubblewrap tests exercised empty home credential directories, dotenv masks, inaccessible host temporary secrets/remotes/audit DB, read-only OS, failed network connections and direct pushes, approved/denied/kill-switched socket pushes, and socket-mediated Solana signing. The host lacks `/workspace`; a private read-only root skeleton supplies that mountpoint without changing host root or requiring overlayfs.
- Real Linux PTY tests returned `armed=false` and unsigned KILL_SWITCH receipts to all three gateways, with zero forwarded dangerous MCP calls. Negative proofs cover unsigned/tampered/wrong-key/wrong-digest receipts, wrong challenge, DENY/TIMEOUT, expiry, tier downgrade, absent signer pin, audit failure, replay, metadata symlinks, and concurrent working-ref changes. SOL/USDC wire signatures verified cryptographically over serialized Legacy messages.
- Exact verification commands and observed results:
  - `CARGO_NET_OFFLINE=true cargo test --workspace --locked`: exit **0**, **64 passed / 0 failed / 0 ignored** (`4` host unit + `29` existing host integration + `19` new sandbox/gateway integration + `12` protocol vectors).
  - `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`: exit **0**, no warnings.
  - `cargo fmt --all -- --check`: exit **0**.
  - `bash -n scripts/signet-run.sh`: exit **0**.
  - `git diff --stat` and protected-path diff inspection: exit **0**, zero edits to `dabao-app/`, `crates/signet-proto/`, `docs/HARDWARE_PINOUT.md`, or `_refs/`.
- Only `ed25519-dalek`, `bs58`, and `base64` were added as direct dependencies; the lockfile and local dependency cache support fully offline verification. [Runbook and API limits](../SANDBOX_GATEWAYS.md), [Host-signer custody and MCP trust assumptions](../THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1).
- Changes remain uncommitted for coordinator audit and fixes.

### `LIVE ON SILICON`

- **Not run in this session.** No USB serial devices, firmware, pinouts, reference sources, or removable media were touched. Existing v1 wire format is unchanged. Physical mid-prompt KILL_SWITCH and perfboard checks remain pending as recorded above.
- **Not broadcast:** Solana verification was offline; no devnet/mainnet RPC submission or chain execution was tested. Ed25519 signing remains outside Dabao, behind the secp256k1 receipt gate.

## 2026-12-10 — Milestone 1 audit corrections

### `COMPILED / SIMULATED`

- Fixed all six review findings: Git global options preserve T3 force-push classification; MCP CLI process failure interrupts open agent input and backpressured writes; unsuccessful upstream exit status propagates; Solana broadcast intent is validated before approval and signer access; signed transaction recovery JSON survives submission errors; JSON-RPC error codes, IDs, and notification behavior follow protocol rules; bounded MCP summaries retain exact full-request digest binding and fit the 4,096-byte USB frame.
- Added **12 audit regression tests**. The tests cover the named Git global options, upstream crashes/malformed output with stdin held open, nonzero exits with stdin closed, stalled upstream writes, invalid IDs and standard error codes, suppressed notification responses, 4,000-character ASCII/control/Unicode commands, zero-approval broadcast rejection, and cryptographically verified recovery output after an injected RPC error. No real RPC submission was made.
- Native workspace verification exposed a playground ownership race: a concurrent fork inherited the `flock` open file description until exec, temporarily extending the lock after the parent closed it. `PlaygroundLock` now explicitly unlocks on drop. A real fork regression verifies ownership ends while the child still retains its inherited descriptor. No retries, skipped tests, or relaxed assertions were introduced.
- Verification on this machine:
  - `CARGO_NET_OFFLINE=true cargo test --workspace --locked`: exit **0**, **76 passed / 0 failed / 0 ignored** (`4` host unit + `29` existing host integration + `19` sandbox/gateway integration + `12` audit regressions + `12` protocol vectors).
  - `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`: exit **0**.
  - `cargo fmt --all -- --check`: exit **0**.
  - `./scripts/check_all.sh` run **natively**: exit **0**, all eight stages passed, including all four real bubblewrap kernel tests, independent positive/negative cryptographic proofs, simulator demo and audit-tamper rejection, shell syntax, startup-barrier source checks, and clean reference-checkout check.
  - `git diff --exit-code -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/`: exit **0**, no protected-path edits.
- Changes remain uncommitted for coordinator final review. [Current behavior and recovery procedure](../SANDBOX_GATEWAYS.md).

### `LIVE ON SILICON`

- **Not run.** No USB devices, removable media, firmware, pinouts, or reference sources were modified. The existing v1 wire format is unchanged; hardware checks remain pending as previously recorded. Solana submission recovery used an offline injected error, with actual broadcast and chain execution unrun.

## 2026-12-10 — Milestone 2 Mission Control cockpit

### `COMPILED / SIMULATED`

- Added `signet-proxy serve [--port 8787] [--sim | --usb PATH] [--expected-pubkey HEX] [--playground DIR]` and a library server supporting port zero. The std-only HTTP/SSE implementation binds IPv4 loopback, checks localhost Host/Origin, rejects ambiguous or oversized HTTP framing, enforces three-second absolute request deadlines, and bounds client/event queues. No socket write holds the simulator prompt mutex. All UI assets are embedded with no external fonts, scripts, styles, or Cargo dependency changes.
- The three-panel cockpit exercises all five real paths: pinned local x402 settlement with a 65-byte payment signature and five simulator ticks; hostile T0-to-T3 policy escalation; immutable-commit Git force pushes with before/after remote SHA evidence; receipt-gated offline Ed25519 Solana signing; and kernel bubblewrap probes for credentials, dotenv masking, network isolation and direct-push rejection. Custom commands stream bounded text, report exit status, and terminate their process groups at five seconds. Invalid UTF-8 cannot expand output beyond the 16 KiB combined cap.
- Browser buttons step a live shared-protocol `FrictionSession` while the worker waits on a condvar. DENY, STEER, idle STOP and mid-prompt STOP produce real signed simulator receipts; the final approval commit also checks STOP. Terminal and browser transports share receipt finalization. Playground reset retains exclusive ownership across directory replacement, replaces simulator keys/state, and clears audit/settlement state. Tamper simulation flips one decision byte in a temporary database copy, observes the exact anchored verification failure, removes the copy, and verifies the live database remains unchanged.
- Added **14 HTTP/SSE integration tests**, all using isolated disposable playgrounds and real TCP on `127.0.0.1:0`. Tests cover every trigger, exact-code Git/Solana approval, cryptographic Ed25519 wire verification, DENY/STOP with unchanged remote HEAD, early-OK rejection, real bubblewrap bypass and command execution, streaming output, output caps, timeout/recovery, reset, tamper detection, origin/framing rejection, SSE initial/live events and heartbeat, and shutdown/lock release.
- Inspected the dashboard in Orca's browser and exercised quote → hostile attack → DENY. Observed `$0.05`, two verified rows, a verified signer pin and unchanged remote SHA. Browser testing found and fixed delayed HTTP snapshots overwriting newer SSE state; an injected older revision was rejected. A command printing an HTML image payload appeared literally, created no image node, and all observed resource requests stayed on the local origin. Preview terminals and the browser tab were closed after inspection.
- Exact verification commands and observed results on this machine:
  - `CARGO_NET_OFFLINE=true cargo test --workspace --locked`: exit **0**, **90 passed / 0 failed / 0 ignored** (`4` host unit + `29` existing host integration + `19` sandbox/gateway + `12` audit regression + `14` cockpit integration + `12` protocol vectors).
  - `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`: exit **0**, no warnings.
  - `cargo fmt --all -- --check`: exit **0**.
  - `./scripts/check_all.sh`: exit **0**, all **8** stages passed, including the new HTTP/SSE suite, every shell script and cockpit CLI syntax, independent cryptographic proofs with nine negative cases, isolated Berlin simulator demo and expected tamper rejection, seven static HAL startup-barrier checks, and clean reference-checkout verification.
  - `git diff --exit-code -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/`: exit **0**, zero protected-path changes.
  - `git diff --exit-code -- Cargo.toml Cargo.lock crates/host-proxy/Cargo.toml`: exit **0**.
  - `git diff --check`: exit **0**.
- Changes remain **uncommitted** on `feat/berlin-cockpit-and-c6` at `4d79ee2` for the coordinator's independent review. [Dashboard operation, API and limits](../SANDBOX_GATEWAYS.md#mission-control-dashboard).

### `LIVE ON SILICON`

- **Not run in this session.** No USB devices, removable media, embedded code, pinouts, or reference sources were changed. Dashboard USB startup, serialized idle/post-action heartbeats and physical operator review are implemented but remain unverified on silicon. Browser simulator mutations are rejected in USB mode, and actions require an explicit trusted signer pin. The v1 wire format exposes no live physical scroll/dial position; the dashboard labels the USB OLED view as a host mirror.
- **Not broadcast:** Solana signatures were verified offline using disposable host Ed25519 keys behind secp256k1 receipt gates. No chain submission, chain acceptance, native Baochip Ed25519 custody, or physical OWC reset was tested or claimed.

## 2026-12-10 — Milestone 2 audit corrections R1–R6

### `COMPILED / SIMULATED`

- **R1:** Tamper checking now exclusively creates a mode-`0600` destination inside a fresh mode-`0700` temporary directory, copies through the newly opened file handle, and removes that directory after verification. A pre-existing `tampered_audit.db` hard link is never opened or replaced. The regression verifies successful tamper rejection, identical live/alias database bytes, unchanged anchored audit verification, and temporary-directory cleanup.
- **R2:** Each prompt latches `cancelled_by_stop` when disarmed. The final simulator commit checks that latch as well as the current armed state. A deterministic unit test transitions to `Approved`, disarms, re-arms, then completes the real signer path and verifies a signed `KILL_SWITCH` receipt; a new prompt can subsequently approve.
- **R3:** Completion uses an explicit result for the current action. Nonzero command exit, timeout and rejected direct bypass mark the pipeline blocked; a succeeding command after a prior denial passes while preserving the prior receipt inspector. Targeted coverage asserts exit `7`, success after DENY, blocked bypass, timeout and corresponding completion logs.
- **R4:** Prompt and receipt telemetry include the structured payment amount and escalation reason. The banner builds its text from those values. Tests exercise 20 automatic quotes followed by the 21st `$0.05` quote, verify `50_000` micro-USDC and `CumulativeQuotaExceeded` on the prompt and denial receipt, and execute the actual dashboard JavaScript to check both `$45.00` and `$0.05` banners. USB reason telemetry stays null because the unchanged v1 receipt omits it.
- **R5:** Every snapshot carries a unique per-server `server_id`, preserved across playground reset. The browser increments its connection generation on SSE open, accepts the live SSE instance, rejects invalidated or wrong-instance POST responses, and enforces increasing revisions within that instance. Tests cover distinct server IDs, reset/HTTP/SSE consistency, same-server reconnects with delayed high-revision responses, server replacement with a lower revision, wrong-instance events/responses, stale same-instance revisions and valid new responses.
- **R6:** Route matching strips optional query parameters. Regression coverage checks `/?view=review`, `/api/state?ts=1`, a trigger with a query string and `/events?retry=1`.
- Added **8 regression tests**: one host unit test and seven integration tests, including two tests executing the complete embedded JavaScript with a minimal DOM and deferred fetch responses. These use Node.js **v24.10.0** built-ins only; no npm packages, Cargo crates, manifests or lockfiles changed. Before fixes, `CARGO_NET_OFFLINE=true cargo test -p host-proxy --test cockpit_server --locked -- --test-threads=1` exited **101** with **14 passed / 4 failed**, reproducing the hard-link overwrite, incorrect command pipeline, absent quota telemetry and query-routing defects. All final regressions pass.
- Inspected the real browser at `/?view=review` after 20 simulator quotes. The next quote displayed **`DABAO SILICON OVERRIDE: T3 ($0.05 · CumulativeQuotaExceeded)`**, with `amount_micro_usdc = 50_000` and the correct pending state. Preview terminals and the browser tab were closed after inspection.
- Exact final verification commands and observed results:
  - `CARGO_NET_OFFLINE=true cargo test --workspace --locked`: exit **0**, unfiltered **98 passed / 0 failed / 0 ignored** (`5` host unit + `12` audit regression + `21` cockpit integration + `29` existing host integration + `19` sandbox/gateway + `12` protocol vectors).
  - `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`: exit **0**, no warnings.
  - `cargo fmt --all -- --check`: exit **0**.
  - `./scripts/check_all.sh`: exit **0**, all **8** offline stages passed, including all JavaScript regressions, independent cryptographic verification, the Berlin simulator demo and expected tamper rejection, shell/CLI checks, seven static HAL barriers and clean reference checkout.
  - `git diff --exit-code -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/ Cargo.toml Cargo.lock`: exit **0**.
  - `git diff --exit-code -- crates/host-proxy/Cargo.toml`: exit **0**.
  - `git diff --check`: exit **0**.
- Changes remain **uncommitted** on `feat/berlin-cockpit-and-c6` at `4d79ee2` for the coordinator's final check and commit. [Current dashboard behavior](../SANDBOX_GATEWAYS.md#mission-control-dashboard).

### `LIVE ON SILICON`

- **Not run.** No USB devices, removable media, embedded sources, pinouts or reference sources were changed. The STOP-latch proof and quota-boundary run used the host simulator; physical cockpit behavior remains unverified. No Solana transaction was broadcast, and no physical OWC ticks were consumed or reset.

## 2026-12-10 — Milestone 3 standalone ESP32-C6 BLE bridge (`esp32c6-bridge/`) & hostile audit fixes

### `COMPILED / SIMULATED`

- Added isolated bare-metal Rust crate `esp32c6-bridge/` (excluded in root `Cargo.toml`, own `[workspace]` + `Cargo.lock` + `rust-toolchain.toml` `1.100.1`, `[profile.dev.package.esp-radio] opt-level = 3`) using `esp-hal 1.1.1`, `esp-radio 0.18.0`, `esp-rtos 0.3.0`, and `trouble-host 0.6.0` (`riscv32imac-unknown-none-elf`).
- Implemented allocation-free `4,096`-byte NDJSON `LineFramer` (`esp32c6-bridge/src/framing.rs`) with `6` host unit tests (`rustc --test esp32c6-bridge/src/framing.rs`: **6/6 passed**, exit **0**).
- Hostile audit against `trouble-host-0.6.0` primary source caught and fixed:
  - **P1-1:** Negotiated `ATT_MTU = 251` permits `248`-byte legal writes while initial `rx`/`incoming` buffers were `244` bytes, and early error exit could race `peripheral.advertise` before HCI `DisconnectionComplete`. Fixed by sizing `MAX_RX_WRITE_BYTES = 252`, rejecting oversized writes cleanly with `AttErrorCode::INVALID_ATTRIBUTE_VALUE_LENGTH`, explicitly rejecting ATT Long Writes (`PrepareWrite`/`ExecuteWrite`) with `REQUEST_NOT_SUPPORTED`, and draining `DisconnectionComplete` before re-advertising.
  - **P1-2:** Redacted local filesystem paths and unrelated laptop USB entries from `docs/evidence/esp32c6_ble_proof.txt`, normalized LF line endings, and acquired negotiated MTU cleanly in `scripts/verify_esp32c6_ble.py`.
  - **P2-1/P2-2/P2-4/P2-5/P3-1:** Added `esp32c6-bridge/README.md`, cleared TX characteristic value on disconnect, aborted pending notification chunks if disconnected, and strengthened `scripts/verify_esp32c6_ble.py` with exact banner match, scan-response UUID check, pre-CCCD RX write test, 248-byte max-MTU single-chunk write test, and TX-clear verification.
- Root offline verification remained completely isolated and clean: `./scripts/check_all.sh` exited **0** (**98/98** host/protocol tests), and `git diff --exit-code -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/ Cargo.lock` exited **0**.

### `LIVE ON SILICON`

- **Verified live on physical ESP32-C6 (`esp32c6 rev v0.2`, `4MB` flash, `WiFi 6, BT 5`, MAC `10:bd:a3:ac:96:a0`)** on `/dev/ttyACM0` after verifying sysfs USB identity `303a:1001` (zero Dabao `1d50:*` attached; zero Dabao touches):
  - `ESPFLASH_SKIP_UPDATE_CHECK=true espflash flash --non-interactive --chip esp32c6 --port /dev/ttyACM0 esp32c6-bridge/target/riscv32imac-unknown-none-elf/release/esp32c6-bridge`: exit **0** (`471,760` bytes / `11.43%`).
  - `timeout -k 2 10 env ESPFLASH_SKIP_UPDATE_CHECK=true espflash monitor --non-interactive --port /dev/ttyACM0`: clean single boot, zero panics/watchdog resets, logged `SIGNET ESP32-C6 BLE BRIDGE | UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6` and `SIGNET-BLE advertising; waiting for client`.
  - `uv run --with bleak python3 scripts/verify_esp32c6_ble.py`: exit **0** against live `SIGNET-BLE` (`D0:BD:A3:AC:96:A0`, `-50 dBm`, `mtu=251`). Verified custom service `8e7f1a10-b2c3-4d5e-9f60-7369676e0001`, exact status banner, pre-CCCD RX write without disconnect, `ping` (`45` B), multi-chunk `challenge` (`438` B), max-MTU single-chunk `248` B write, exact `4,096` B wire boundary, `4,097` B & `5,011` B `frame_exceeds_4096_bytes` rejections + recovery, invalid non-object/UTF-8 rejections, CRLF + write-without-response, TX clear across disconnect, and 3 consecutive connect/disconnect/re-advertise cycles. Full transcript: [esp32c6_ble_proof.txt](../evidence/esp32c6_ble_proof.txt).
- **`PENDING ON SILICON`:** Physical 3.3V UART wiring from ESP32-C6 to Dabao reserved pins `PC11`/`PB3` (deferred post-Berlin); Dabao `signet-proxy serve --usb /dev/ttyACM0` live session; Dabao perfboard transfer and mid-prompt `PC8` override.

## 2026-12-10 — Product review and demo evidence

### COMPILED / SIMULATED

- Reviewed the supplied chat exports, local Neon coordination and worker records, and current code against the December 9 bench record. The active plan now keeps the verified breadboard for Berlin and leads with the payment decision. The payer in the demo is a fixed fixture address. Receipt-signature verification succeeds against the signer, and chain acceptance needs an enrolled payer. [Current scope](../CONTEXT.md), [Payment proof limits](../THREAT_MODEL.md#payment-proof-and-stop-boundary)
- `./scripts/check_all.sh` exited `0` with 98 Rust workspace tests, all 8 stages, and all 9 independent crypto negatives. The fresh demo verified 3 rows. A 1-byte audit change was rejected. An occupied demo directory was rejected with exit `2`, and its audit database was byte-for-byte unchanged. A separate concurrent run check produced one exit `0` and one exit `2`.
- A fresh Linux sandbox returned `/workspace` with a masked `.env` and empty SSH directory. A non-interactive Git gate denial returned exit `1` with the bare remote at its original commit. [Gateway runbook](../SANDBOX_GATEWAYS.md)
- The simulated cockpit showed the 5¢ authorization, the $45 escalation and denial, and the audit tamper rejection. Updated its labels to identify simulator policy, the local payment fixture, and offline Solana signing. `node crates/host-proxy/tests/cockpit_ui_regressions.js amount-banner` exited `0` with checks for simulator and USB labels.
- `./scripts/handoff.sh` exited `0`. Temporary checkout checks covered clean and dirty status, link rebasing, and preserving the previous handoff if the context file is missing. An unreadable context caused generation to exit `2`. `shellcheck --severity=warning scripts/handoff.sh scripts/berlin_demo.sh scripts/check_all.sh` and `git diff --check` exited `0`.

### LIVE ON SILICON

This session did not observe a connected Dabao or run a physical test. The December 9 bench evidence remains the basis for the Sprint 1 gate.

### PENDING ON SILICON

Verify the physical STOP switch during a pending disposable tool action and confirm that the remote and spend stay unchanged. Pin the known signer for the first USB cockpit run. [Bench priorities](../CONTEXT.md#active-stage-gate)

## 2026-12-10 — Berlin bench physical STOP during Git review

### COMPILED / SIMULATED

- `./scripts/check_all.sh` exited `0` with all eight stages. The focused test `cargo test --locked -p host-proxy --test gateways_and_sandbox real_linux_pty_unsigned_kill_switch_blocks_all_three_gateways -- --exact` exited `0` with one pass.
- The [project review skill](../../.agents/skills/signet-project-review/SKILL.md) retains the intent, simplification and evidence workflow for substantial reviews. The skill validator exited `0`.

### LIVE ON SILICON

- `./scripts/flash_dabao.sh signet --hw-all` built successfully on the first attempt but exited `1` when the stale bootloader storage device disappeared during mount. After a physical RESET, the same command exited `0`, copied the app image, and cleanly unmounted `BAOCHIP`. After the operator pressed PROG, probing the stale mass-storage entry prompted Linux to enumerate Xous as `1d50:6197`. The reference checkout was clean.
- `./target/debug/signet-proxy doctor --usb /dev/ttyACM0 --timeout-ms 3000` exited `0` and reported `armed=true` and `50000 micro-USDC` spent (5 ticks). A pinned `git-gate --force` request targeted only a disposable local bare `main`. While the request was pending, the operator opened the red toggle and reported `KILL_SWITCH` on the OLED.
- The gate exited `1`. The local `gateway_events` row was `KILL_SWITCH|0|invalid signature bytes: signature error` and the signed audit chain had zero rows. The bare remote commit stayed `c964577da7493b1d219762fb6486cdb427c46b38` while the requested commit was `f352c4c752eac52d3ac7feb306a1c8fc0f421468`. `./target/debug/signet-proxy ping --usb /dev/ttyACM0` exited `0` and reported `armed=false` and the same `$0.050000` spent. The test used zero payment ticks. [Repeat the check](../SANDBOX_GATEWAYS.md#check-physical-stop-over-usb)

### PENDING ON SILICON

The USB cockpit approval flow and perfboard transfer remain pending. [Current scope](../CONTEXT.md)

## 2026-12-10 — Berlin Mission Control walkthrough

### COMPILED / SIMULATED

- `./scripts/check_all.sh` exited `0` with 99 Rust tests and all eight stages. The cockpit regression tests cover an unknown device tier during USB review, a signed denial, an unsigned STOP, and a disconnected USB link.
- In a fresh Orca browser rehearsal, the local fixture accepted the 5¢ authorization. The simulator escalated the $45 request and recorded a signed denial with spend unchanged at 5¢. The browser detected a one-byte audit edit, and `signet-proxy verify-log --expected-min-rows 2` against that session's original database exited `0` with two verified rows. The simulated STOP blocked a pending Git request with the scratch remote unchanged and spend still at 5¢.
- Inspected Orca screenshots at desktop width and at 390 and 320 CSS pixels. The two phone viewports had no horizontal overflow. [Walkthrough](../SANDBOX_GATEWAYS.md#mission-control-dashboard)

### LIVE ON SILICON

- `./target/debug/signet-proxy doctor --usb /dev/ttyACM0 --timeout-ms 3000` exited `0` on Xous USB `1d50:6197` with the switch armed and 5 of 100 autonomous ticks used. A fresh pinned USB cockpit started, and its browser showed **Dabao · USB**, **Armed**, and **$0.05** used.
- In the USB dashboard, the operator selected the $45 request, read $45 on the OLED, and pressed physical DENY. The host received `T0 → T3 / DENY` from the pinned Dabao signer. Mission Control showed one verified receipt and $0.05 used. The payment result was `402` with zero authorization signature bytes. `signet-proxy verify-log --db <USB playground>/audit.db --expected-pubkey <Dabao pin> --expected-min-rows 1` exited `0` with head `7c4c7c3e160ceed974c858ecdc722e829b7a049331b8192a2ddff6ee64ea839f`. The browser detected a one-byte edit in a copy and verified the original audit.
- During the same USB session, the operator requested a scratch Git force-push and flipped STOP during review. The event stream showed a pending request with no device tier and then `KILL_SWITCH`. The OLED showed `KILL_SWITCH`, and the browser showed **Stopped** and identified the unsigned response. A read-only query of `gateway_events` returned `KILL_SWITCH|0|invalid signature bytes: signature error` with exit `0`. Scratch `main` stayed at `7cc4c9873f880b6f570df38add3d9ab6e56c0e6b`, spend stayed at 50,000 micro-USDC, and `verify-log` with the same signer, head and minimum rows exited `0` with one signed receipt.

### PENDING ON SILICON

- Live 5¢ authorization through the browser remains unrehearsed to preserve hardware budget. The [December 9 CLI run](#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c) verified live automatic authorization.

## 2026-12-10 — Additional USB payment and Solana checks

### COMPILED / SIMULATED

- The USB cockpit assembled an Ed25519-signed Solana transaction on the host. Its requested cluster was devnet, its blockhash was the offline all-zero placeholder, and the result showed `SIGNED OFFLINE — NOT BROADCAST`. Read-only inspection of the cockpit JSON and `openssl pkeyutl -verify` against the extracted transaction message and signer public key exited `0`.
- A read-only `getLatestBlockhash` call to `https://api.devnet.solana.com` returned a blockhash and last valid block height (exit `0`). The check established RPC reachability.

### LIVE ON SILICON

- The USB cockpit's pinned audit verified five receipts with `signet-proxy verify-log --db <USB playground>/audit.db --expected-pubkey <Dabao pin> --expected-min-rows 5 --expected-head 7425bd521457e6fadde47ab6e905d87afc207b2133d7fa1a37e4c3485ac50ecd` (exit `0`). After the earlier $45 denial, the operator approved a $45 fixture request and then a 5¢ fixture quote. Both were T3 and carried 65-byte authorizations. The counter rose from 50,000 to 45,100,000 micro-USDC (4,510 ticks). A later 5¢ request reached T3 and was denied. These requests used the local fixture.
- The operator then approved the Solana tool intent through Dabao (T3). The receipt left the x402 counter unchanged. The host retained and used the Ed25519 signing key. [Solana gateway](../SANDBOX_GATEWAYS.md#construct-a-solana-transaction-offline)

### PENDING ON SILICON

- A single model-backed sandbox session still needs to demonstrate a live MCP/API action and the Git publish path with physical decisions. A confirmed Solana devnet transfer from the direct USB gateway remains unverified. [Demo sequence](../SANDBOX_GATEWAYS.md#berlin-demo-sequence)

## 2026-12-10 — Host-side live gateways

### COMPILED / SIMULATED

- `CARGO_NET_OFFLINE=true cargo test --workspace --locked` exited `0` with 110 tests. The original 99 tests passed. The added coverage exercised live config validation, Git PAT handling, kernel Bubblewrap isolation, curl argument confidentiality, issue and webhook approval gating, and Solana recovery fields.
- `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo fmt --all -- --check`, `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy`, and `bash -n scripts/signet-run.sh` each exited `0`.
- `git diff --exit-code cf0bca2 -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/ Cargo.toml Cargo.lock crates/host-proxy/Cargo.toml` exited `0`.
- The release binary read public issue `rust-lang/rust#31844` with `gh-issue-gate --read-only` using a fresh temporary audit DB. It exited `0` and returned the expected issue URL. The live Solana CLI reached a deliberate simulator `DENY` after devnet genesis and blockhash queries. The Solana command exited `1` with no signed transaction in stdout.

### PENDING ON SILICON

Run the credentialed GitHub push, issue comment or closure, comms webhook delivery, and funded Solana Devnet transfer through confirmation with physical Dabao decisions. [Live gateway setup](../SANDBOX_GATEWAYS.md#use-live-host-gateways)

## 2026-12-10 — Documentation and handoff verification

### COMPILED / SIMULATED

- The Python link check found zero broken targets or fragments across 21 Markdown files, including the generated handoff. It resolved Xous citations against the clean local reference checkout.
- `./scripts/handoff.sh`, `shellcheck --severity=warning scripts/handoff.sh`, and `git diff --exit-code ad0e4ea -- docs/HARDWARE_PINOUT.md dabao-app/ crates/ _refs/ Cargo.toml Cargo.lock` each exited `0`.
- `./scripts/check_all.sh` exited `0` with all eight stages and 110 Rust tests in a temporary verification copy with the clean Xous reference checkout. The direct child-worktree run exited `128` at stage 8 because `_refs/xous-core` was absent.

## 2026-12-10 — Live External Integrations Proof on Physical Dabao (GitHub, Webhook, Solana Devnet)

### LIVE ON SILICON

The run used the `bwrap` CLI gateway over the host Unix socket and physical Dabao decisions over USB.

#### Pre-flight and Linux bubblewrap isolation

- `signet-proxy doctor --usb /dev/ttyACM0` exited `0` on USB device `1d50:6197` with pinned signer `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b`. Dabao reported `armed=true` and `spent=$45.100000` (4,510 x402 one-way counter ticks).
- The host-only `~/.config/signet-live.env` had mode `0600` and was invisible in `bwrap` (`SANDBOX_ENV_HIDDEN=OK`). `/workspace/.git/config` contained zero GitHub personal access tokens (PATs). Direct `git push origin main` from the sandbox failed with `Could not resolve host: github.com` (`DIRECT_PUSH_BLOCKED_BY_BWRAP=OK`).
- `gateway-call gh-issue-read --issue 1` exited `0` inside `bwrap`. The host socket returned the open issue “Verify Signet hardware release gate” with zero Dabao prompts. [GitHub Issue #1](https://github.com/epicexcelsior/signet-demo/issues/1)
- The sandbox created commit `69097f3490d1a90eaada5f1a2d00b71ce5d569fd` (“Signet live hardware-gated release commit”) on baseline `ddb1673587f5013bd2901a25cab55e3e7602493a`.

#### Round 1 — Three physical denials

- `git-push --branch main`, `gh-issue-comment --issue 1`, and `webhook-send --channel signet-demo` each exited `1` after a physical DENY with `signet-proxy error: decision DENY`.
- Post-denial GitHub checks found `main` still at `ddb1673587f5013bd2901a25cab55e3e7602493a` and Issue #1 still at zero comments. The gateway sent zero webhook requests.

#### Round 2 — Four physical T2 approvals

The operator scrolled through each request and held OK on Dabao.

1. **GitHub push.** The gateway exited `0`, and the GitHub API verified that `main` advanced to `69097f3490d1a90eaada5f1a2d00b71ce5d569fd`. [GitHub commit](https://github.com/epicexcelsior/signet-demo/commit/69097f3490d1a90eaada5f1a2d00b71ce5d569fd)
2. **GitHub Issue #1 comment.** The gateway exited `0`, and the GitHub API verified one comment. The challenge was `gh-issue-f8328eb998ca6af6970a8dd912622366a6f0f8ee57ebe35330278719a64063b1`. [Approved comment](https://github.com/epicexcelsior/signet-demo/issues/1#issuecomment-7592695736)
3. **Comms webhook.** The gateway exited `0`, and `ntfy.sh` returned HTTP `200` for “Signet live proof: commit 69097f34 approved on physical Dabao”. The challenge was `webhook-d0946e7083db51f22f08489bcea365a5a56a92f004988b7787deac01783bf423`. Destination omitted; owner confirmed this was a public disposable demo topic. Rotate it before another live run.
4. **Solana Devnet transfer.** The gateway exited `0` with `confirmation_status: finalized` via Helius Devnet RPC. It transferred 0.001 SOL (1,000,000 lamports) from the disposable host keypair (mode `0600`) with public address `Gthb9V7sQ8yd5ZstYVaJL7eRM6BpMbFiLJrVR7UfWhhK` to `81xZtihSF6tooLfTs5jguWvXLUpFxtEbPncF9bHGQLwM`. The signature was `4bZYtEShffYEZF1hhyMqUieFwmHsxoEVudfBWae7pZ5dmucJuSCx5fn8vFgxo88jJ8omuKaz2i8DMn6uPsKvk7VQ`, and the challenge was `solana-f4595e4f4f96486d5130e36220e5422bc598718f6684ee4a400c2789fbef5969`. [Devnet transaction](https://explorer.solana.com/tx/4bZYtEShffYEZF1hhyMqUieFwmHsxoEVudfBWae7pZ5dmucJuSCx5fn8vFgxo88jJ8omuKaz2i8DMn6uPsKvk7VQ?cluster=devnet)

#### Audit chain and spend

- `signet-proxy verify-log --db /tmp/signet-live-proof/audit.db --expected-pubkey 02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b --expected-min-rows 7` exited `0` and printed `OK: verified 7 signed hash-chained entries in /tmp/signet-live-proof/audit.db (head=5572526abbc835a4bc72beb1f5d082acd4cd28308cffa5dcaf09e1a4a647ff54)`.
- Post-run `signet-proxy ping --usb /dev/ttyACM0` exited `0` with `armed=true | spent=$45.100000`. The run used zero x402 hardware counter ticks.

#### Operational notes

- Live clone setup hit `os error 2` opening `.git/info/exclude`. `safe_git()` disables Git templates via `-c init.templateDir=`, so the clone lacked `.git/info`. The host now creates that directory before opening `exclude`.
- After a prior Step 4 timeout, a stale `Pong` desynchronized the serial exchange. The operator drained `/dev/ttyACM0`, and the fresh exchange succeeded.

### COMPILED / SIMULATED

- The offline regression test `playground::tests::live_clone_creates_git_exclude_without_templates` clones a local remote with `safe_git()`, checks that `.git/info` starts absent, and verifies that `/.env` appears in `.git/info/exclude`. A routine `git add -A` stages the release file and leaves `.env` untracked. The focused run reproduced `os error 2` without directory creation (exit `101`, one failure) and passed with the fix (exit `0`, one pass).
- On December 11, `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy` and `./scripts/check_all.sh` exited `0`. All eight stages passed, including 114 Rust tests and nine independent cryptographic rejection checks.
- `shellcheck --severity=warning scripts/signet-demo.sh scripts/signet-run.sh scripts/handoff.sh scripts/check_all.sh scripts/berlin_demo.sh` and `git diff --exit-code cf0bca2 -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/ Cargo.toml Cargo.lock crates/host-proxy/Cargo.toml` exited `0`. The Python link check exited `0` across 20 tracked Markdown files with zero broken local targets or fragments.
- December 11 read-only provider checks found the same GitHub `main` head and Issue #1 comment. Solana's public Devnet RPC reported a finalized transfer of 1,000,000 lamports between the recorded addresses. The seven-row audit result above comes from the December 10 run record. The original audit database was unavailable locally during finalization.

### PENDING ON SILICON

- Transfer Dabao from the breadboard to perfboard. [Perfboard procedure](../PERFBOARD_GUIDE.md)
- Wire and test Dabao-to-ESP32-C6 UART on `PC11`/`PB3` after Berlin. [Wiring and bring-up](../HARDWARE_PINOUT.md)
- Run the browser-driven Mission Control walkthrough in live mode with physical Dabao decisions and verify the external effects. [Mission Control walkthrough](../SANDBOX_GATEWAYS.md#mission-control-dashboard)

## 2026-12-11 — Bit Playdate Mission Control, OpenCode bwrap, Kev Radar, and Hostile Audit

### COMPILED / SIMULATED

- **Branch isolation:** Branched `feat/bit-playdate-opencode` from verified `master` (`8766336` untouched as instant Berlin fallback) via 4 strictly file-isolated parallel Codex (`gpt-6.1-sol`) workers merged cleanly with zero conflicts, followed by cross-module glue integration and a read-only `xhigh` Hostile Auditor gate.
- **Animated 1-bit Bit OLED + `UiTick` + OWC slot 129 (`crates/signet-proto/`, `dabao-app/`):**
  - Added canonical `no_std` 32×32 Bit sprites (`crates/signet-proto/src/bit_sprites.rs`) and 128×64 scene layout (`crates/signet-proto/src/oled_scene.rs`), exported 10 scaled 4× amber-on-black PNG previews under [docs/oled_previews/](../oled_previews/README.md).
  - Added additive `WireFrame::UiTick(UiTick)` + non-blocking Xous scalar telemetry (`SERVER_NAME_SIGNET_UI_TELEMETRY`) with off-thread CID resolution (`dabao-app/signet-vault/src/hardware.rs`) and whole-line atomic USB TX (`dabao-app/signet-comms/src/ndjson_tx.rs`).
  - Rotated `SIGNET_SPEND_OWC_OFFSET` to slot `129` (`policy_epoch = 2`, `$5.00` = `500` ticks autonomous T0 ceiling) in `dabao-app/signet-vault/src/main.rs`.
- **3D Tactile Playdate Light LCD Mission Control (`crates/host-proxy/src/cockpit.rs`, `cockpit_ui.html`):**
  - Replaced local sprite tables with `signet_proto::bit_sprites` served via `GET /api/sprites` and asserted byte-for-byte identical to `cockpit_ui.html` (`served_sprites_match_every_offline_u32_row_and_animation_frame`).
  - Wired live USB `UiTick` forwarding + idle draining (`crates/host-proxy/src/transport.rs`), `POST /api/usb/reconnect`, `POST /api/mode`, `GET /api/connectors`, and `XOUS MMU · 700MHZ BIO · RRAM OWC` popover.
  - Verified 4 headless Chrome `1440×900` screenshots (`docs/cockpit_previews/cockpit_{idle,review,approved,stopped}.png`) with zero horizontal overflow (`scrollWidth == clientWidth`).
- **OpenCode in `bwrap` + Kev One-Way Radar + Standardized Connectors (`crates/host-proxy/src/{llm_egress,kev_triage,connectors,mcp_proxy,sandbox,gateway,gateway_cli,main}.rs`):**
  - Added allowlisted HTTPS CONNECT egress over a separate private Unix socket (`/run/signet/llm/egress.sock`) with DNS-resolution SSRF defense, `llm-bridge` in-sandbox loopback forwarder (`NO_PROXY=localhost,127.0.0.1,::1`), and `signet-proxy run-opencode-demo`.
  - Added `POST /v1/systemone` Kev client + offline fallback with strict one-way fail-closed escalation (`escalate_tier`) and redacted metadata for live MCP calls.
  - Added pure-stdlib `connectors.toml` parser/validator, receipt-gated `ConnectorCall` over `gateway.sock`, and `signet-proxy init-mcp` for OpenCode, Claude Code, Cursor, and Codex.
- **Secret audit & opt-in window tiler (`docs/SECRET_AUDIT.md`, `scripts/signet-demo.sh`):**
  - Audited full git history in [SECRET_AUDIT.md](../SECRET_AUDIT.md) (zero PAT/Helius/OpenRouter/private-key leaks; conservative FAIL flagging existing live `ntfy.sh` topic URL in `docs/LAB_LOG.md:374` to confirm/rotate before making the repo public).
  - Added opt-in `--arrange-windows` guarded by explicit interactive TTY `[y/N]` confirmation.
- **Hostile Audit & Verification Commands (all exit `0` after fixing all 6 medium/low findings):**
  - `rustc --edition 2021 --test dabao-app/signet-comms/src/ndjson_tx.rs -o /tmp/test_ndjson_tx && /tmp/test_ndjson_tx` — exit `0` (5/5 passed).
  - `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` — exit `0` (all 8/8 gates: workspace tests including 29 `cockpit_server`, 14 `opencode_kev_connectors`, 13 `host-proxy` unit, 12 `audit_fixes`, 19 `gateways_and_sandbox`, 10 `live_integrations`, 12 `golden_vectors`, 4 `oled_previews`; clippy `-D warnings`; `cargo fmt --check`; bash syntax; 9-case independent crypto proof; Berlin sim demo; 7-entrypoint HAL barrier check; clean `_refs/xous-core`).
  - `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy` — exit `0`.
  - `CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --build-only` — exit `0` (`apps.uf2` 1.4M, `loader.uf2` 237K, `xous.uf2` 2.3M; `_refs/xous-core` clean; board NOT flashed).

### PENDING ON SILICON

- Flash `apps.uf2` from `feat/bit-playdate-opencode` (`./scripts/flash_dabao.sh signet --hw-all`) and verify animated Bit on the 128×64 OLED, live ALPS knob `ui_tick` mirroring in Mission Control, OWC slot `129` (`$5.00` cap, `policy_epoch = 2`), rising/descending piezo chimes, and live sandboxed OpenCode against GitHub Issue #1.

## 2026-12-11 — Mission Control simplification and framebuffer mirror

- **COMPILED / SIMULATED.** Idle Mission Control dropped from 300 to 92 visible words at 1440×900 after the readability pass. The browser exercised $45 review and denial, an approved scratch Git push, STOP, and rejection of the one-byte tampered audit copy. Each 128×64 canvas matched all 8,192 pixels from its server framebuffer. Layouts at 320, 390, and 1440 CSS pixels had zero horizontal overflow. [Idle](../cockpit_previews/cockpit_idle.png) · [Review](../cockpit_previews/cockpit_review.png) · [Approved](../cockpit_previews/cockpit_approved.png) · [Stopped](../cockpit_previews/cockpit_stopped.png) · [OLED frames](../oled_previews/README.md)
- **COMPILED / SIMULATED.** The installed OpenCode CLI ran from the dashboard inside `bwrap`. The host gateway fetched the public issue, the model committed only `SIGNET_OPENCODE_DEMO.md` locally, and a simulator DENY blocked the requested push. `signet-proxy verify-log` exited `0` with one signed denial and an anchored head. The scratch remote ref matched its starting commit. A separate local fixture proved STOP across re-arm, cleanup of the gateway socket, and detection of a late rate-limit error after the 8 KiB visible log cap. `signet-proxy init-mcp --sim` exited `0` and returned four client snippets. [Public issue](https://github.com/epicexcelsior/signet-demo/issues/1)
- **COMPILED / SIMULATED.** The read-only audit found stale outcome cards, live Solana status misclassification, late provider errors hidden by the display cap, and STOP cancellation races. The implementation clears stale outcomes, uses gateway confirmation fields, parses provider errors independently of the visible log, and checks the STOP latch across gateway dispatch and receipt handling. The USB path retains a verified device receipt in the signed chain when STOP blocks host release.
- **COMPILED / SIMULATED.** `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` exited `0` with eight gates and 148 Rust tests. `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy` exited `0`. `CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --build-only` exited `0` and generated `apps.uf2`, `loader.uf2`, and `xous.uf2`. The five standalone NDJSON TX tests and the `signet-proto --no-default-features` check exited `0`. The Xous reference checkout was clean.
- **PENDING ON SILICON.** Flash the app image, compare the OLED with its USB mirror during physical input, and verify an approved OpenCode push to the disposable live repository. Live GitHub writes, ntfy delivery, and Solana Devnet settlement from this build remain pending. The Alert card shows the verified HTTP status and destination host. The private destination URL stays in the live configuration. [Bench procedure](../SANDBOX_GATEWAYS.md#mission-control-dashboard)

## 2026-12-11 — Dabao USB heartbeat timeout after framebuffer flash

- **LIVE ON SILICON.** The app-only image enumerated as Xous (`1d50:6197`) and Bit was moving. `signet-proxy doctor --usb /dev/ttyACM0 --timeout-ms 3000` exited `1`. A three-second passive capture found 25 malformed lines and seven parsed ticks. Parsed framebuffer lengths included 2,560 and 3,072 hex characters where the protocol requires 2,048. A second app-only image paced device writes in 128-byte chunks, but `doctor` still exited `1` and the capture included a truncated 384-character framebuffer.
- **COMPILED / SIMULATED.** The Corigine endpoint write was restoring both USB interrupts and clearing pending events from inside `serial_port.write()` while the surrounding CDC buffer update still held its interrupt mask. The build applies a patch that restores the caller's prior mask and leaves pending events for the handler. `CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --build-only` exited `0`, the reference checkout was clean afterward, and the six standalone NDJSON transmit tests exited `0`. `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` exited `0` with all eight gates. [USB driver patch](../../scripts/patches/dabao-usb-irq-mask.patch)
- **PENDING ON SILICON.** Install `loader.uf2`, `xous.uf2`, and `apps.uf2` with `./scripts/flash_dabao.sh signet --hw-all --full`. Verify the heartbeat and inspect the complete OLED frames before starting the live dashboard.
- **LIVE ON SILICON.** After the full flash, Xous enumerated as `1d50:6197`. A five-second passive capture found nine complete 2,048-character framebuffers and no malformed lines. Consecutive `doctor --usb /dev/ttyACM0 --timeout-ms 3000` checks returned armed and zero spend. A cockpit startup still reproduced a decode error from duplicate non-object line tails when the tty reopened. The host now discards up to 4,096 bytes of those tails during an exchange and still fails closed on malformed JSON objects. The focused PTY regression, `./scripts/check_all.sh`, and the locked release build exited `0`.
- **LIVE ON SILICON.** A pinned USB cockpit opened on the rebuilt host. Chrome matched all 8,192 canvas pixels against the received 1,024-byte framebuffer. A disposable Git push reached physical review, and its first page reported scroll `1/5`. The bench used a local scratch remote and zero OWC ticks.
- **LIVE ON SILICON.** Physical encoder inputs advanced the mirrored scratch Git review from page 1 to page 3. That run expired on the host without a receipt and left the scratch ref unchanged. The host had a 65-second serial deadline while the gateway gave Dabao a 120-second review window. The serial wait now uses the bounded challenge lifetime plus transport time. The gateway still checks expiry before releasing a protected action.
- **COMPILED / SIMULATED.** Increased action labels, status pills, and evidence controls. The browser keeps the last valid frame with a paused label during interruption. Repeated state events no longer rebuild the unchanged audit and receipt views. Chrome measured a 2.0-second simulator result scene with zero horizontal overflow at 320, 390, and 1440 pixels. The two-second Dabao result image built successfully and awaits app flash.
- **LIVE ON SILICON.** The updated USB dashboard streamed 26 revisions during a 15-second Chromium check that also exercised the reconnect handlers. The browser reported one navigation, the initial page load, zero blank OLED samples after the first frame, and zero script errors. The host still reported a complete frame and 14 net detents after the check. The locked release build, build-only firmware command and all eight `check_all.sh` gates exited `0`.

## 2026-12-11 — OLED review and live inspector

- **LIVE ON SILICON.** The previous image released a scratch Git push after physical approval. `signet-proxy verify-log` exited `0` with the known Dabao signer, one signed receipt and an anchored head. `git rev-parse refs/heads/signet-demo` matched the full commit reported by the gateway. This was a local scratch remote.
- **COMPILED / SIMULATED.** Bit reads a request slip, stamps an approval, braces against the denial gate, and holds a visible lock on STOP. The segmented bar and page count follow actual review state. The renderer retains the full case-sensitive review text and two-second result hold. [OLED previews](../oled_previews/README.md)
- **COMPILED / SIMULATED.** Chrome showed real sandbox output in **Live terminal** before the process exited. The inspector distinguished local Kev rules (`T0` kept) from the simulator signer's `T3` denial. A loopback service fixture received one metadata-only `POST /v1/systemone`, raised `T2` to `T3` in Smart mode, and received no request after switching to Strict. The fixture and browser scripts exited `0`. The browser matched all 8,192 pixels in each of four simulated scenes. [Live inspector preview](../cockpit_previews/cockpit_inspect.png) · [Runbook](../SANDBOX_GATEWAYS.md#watch-the-request-and-verify-a-result)
- **COMPILED / SIMULATED.** `CARGO_NET_OFFLINE=true ./scripts/check_all.sh`, `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy`, and `CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --build-only` exited `0`. The Xous reference checkout remained clean after the build.
- **LIVE ON SILICON.** After the app flash, USB first reported the bootloader (`1d50:6196`), then enumerated Xous (`1d50:6197`). Some split host heartbeats timed out while OLED telemetry was active. A direct single-write probe received Pong and the rebuilt host passed eight of nine fresh `doctor --usb /dev/ttyACM0 --timeout-ms 3000` checks. `./scripts/signet-demo.sh --ui --usb /dev/ttyACM0` started the USB dashboard, and Chrome matched all 8,192 canvas pixels against the board framebuffer. The new idle Bit matched every pixel on the left panel of the exported preview. A remaining timeout means fresh startup is intermittent.
- **COMPILED / SIMULATED.** The locked host release build exited `0` with the single-write heartbeat change. Larger challenge frames still use paced serial writes.

## 2026-12-11 — OpenCode and Kev activity trace

- **COMPILED / SIMULATED.** The trace reports the active sandbox gateway call, whether Kev was skipped or consulted, the assessment source and reason, and the signer decision. The host log retains each assessment and Live terminal exposes the capped process output. `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` and the locked release build exited `0`. Chromium verified the running terminal and inspector, and a loopback Kev fixture verified a metadata-only T2-to-T3 response and no Strict-mode call.

## 2026-12-11 — Kev demo modes and proof boundary

- **COMPILED / SIMULATED.** `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` and the locked release build exited `0`. The targeted cockpit test held a loopback connection open past the Kev deadline. Signet requested T2 review for a T0 fixture and verified one signed simulator DENY with zero spend.
- **COMPILED / SIMULATED.** The loopback Kev fixture accepted the action label, floor and hash, with no review text, and returned a T2-to-T3 assessment. No Kev request was made in Strict. Chromium verified all three terminal copy buttons and no horizontal overflow at 390 and 1440 pixels. The fixture and browser checks exited `0`. [Demo runbook](../SANDBOX_GATEWAYS.md#demo-kev-with-dabao)
- The original Kev work shipped the client, deterministic rules and fail-closed review path. At that point, the combined model and silicon run was still pending. The earlier HTTP response was a test fixture. [Later bench proof](#2026-12-11--local-kev-with-usb-mission-control)

## 2026-12-11 — Local Kev with USB Mission Control

- **COMPILED / SIMULATED** for the signer. The actual local Kev-0.8B model served `POST /v1/systemone`. For a scratch Git push, it returned `allow` and a normalized score of 49/100. Signet kept T2 and verified a simulator-signed DENY. The probe exited `0`.
- **LIVE ON SILICON** through review. `./scripts/signet-demo.sh --ui --usb /dev/ttyACM0 --live --kev-url http://127.0.0.1:8009` passed its USB doctor check and started Mission Control. The previous dashboard was running a replaced executable and bubblewrap could not open it. After restart, live GitHub synchronization passed and the dashboard received a real Kev `allow` from the local service. The live Git push entered physical review at its T2 floor.
- **LIVE ON SILICON / EXTERNALLY VERIFIED.** The operator approved on Dabao. The pinned T2 ALLOW receipt matched the GitHub push challenge. `verify-log` exited `0` with one signed entry. An independent `gh api` read of the demo repository's `main` exited `0` and matched the released commit. [Released commit](https://github.com/epicexcelsior/signet-demo/commit/ac75510acb1b1438cf72a695697deba5fde185d0)

## 2026-12-11 — Berlin closeout

- **LIVE ON SILICON / EXTERNALLY VERIFIED.** The completed demo used local Kev-0.8B, physical Dabao approval, a pinned signed receipt, and an independently confirmed GitHub push. [Bench evidence](#2026-12-11--local-kev-with-usb-mission-control)
- **COMPILED / SIMULATED.** `CARGO_NET_OFFLINE=true ./scripts/check_all.sh`, the locked release build of `signet-proxy`, and `CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --build-only` exited `0`. Chromium refreshed the [Mission Control previews](../cockpit_previews/) and verified 8,192 matching canvas pixels per simulated scene, zero horizontal overflow at 320, 390, and 1440 pixels, sandbox output streaming, signed review, STOP, and rejection of the tampered audit copy. The browser check exited `0`.
- **PENDING ON SILICON** after Berlin. Finish the revised OLED transition sweep and verify an OpenCode-initiated live push with physical approval in one run. [Current status](../CONTEXT.md#active-stage-gate)
