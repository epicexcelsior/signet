# Signet Overnight Sprint 1 Hardening Report

> **Status update (2026-12-09 PM):** The Wednesday morning checklist's Sprint 1 gate (`bench-all-smoke` Steps 3+4 + `signet --hw-all` Step 5 over USB-C) **PASSED LIVE ON SILICON**; see [PM lab evidence](../LAB_LOG.md).
> Physical mid-prompt `PC8` override on `signet --hw-all` and perfboard transfer/post-solder checks remain pending; the overnight report below is historical.

- **Branch:** `overnight/sprint1-hardening`
- **Date (UTC):** `2026-12-09`
- **Hardware Guardrail:** Zero physical hardware touches (CrossBar Dabao `HMV91R` unplugged throughout; zero USB flashes, zero `/dev/ttyACM0` access, zero hardware OWC ticks burned; `_refs/xous-core` unmodified; `docs/HARDWARE_PINOUT.md` untouched in Milestone 4).

## 1. Executive Summary (Milestones 1–4)

| Milestone | Commit | Scope Delivered |
|---|---|---|
| **M1 — Stage Gate & Anti-Drift Lock** | `49d549c` | Locked canonical Sprint 1 Active Stage Gate & Sprint 2 scope fence across repo docs (`AGENTS.md`, `docs/CONTEXT.md`, `docs/HARDWARE_PINOUT.md`, `docs/PROTOCOL.md`, `docs/ADR.md`, `docs/THREAT_MODEL.md`, `dabao-app/README.md`) and added `docs/claude-settings.usb.example.json`. |
| **M2 — Independent Crypto Anti-Lie Proof** | `fd8c459` | Built pure-Python verifier (`scripts/verify_crypto_independent.py`) + proof log (`docs/evidence/crypto_verify_proof.txt`) checking `EIP-712` / `EIP-3009`, `SIGNET_RECEIPT_V1`, `SIGNET_AUDIT_V2` SHA-256 chain, live Rust `k256` signatures, and 9 automated negative tamper/malleability/recovery-parity break-it tests. |
| **M3 — Offline Berlin Demo & OWC Guard** | `b1c5a8f` | Added offline demo harness (`scripts/berlin_demo.sh` supporting `--sim` and `--usb`), added `--sim-key-file` to `signet-proxy` (unified simulator signer across hook + x402 with negative tests), added `MAX_OWC_TICKS = 10_000` (`ONEWAY_MAX_VALUE`) wear-limit pre-check + compile-time assertions in `dabao-app/signet-vault`, and documented OWC demo budget rules in `docs/CONTEXT.md`. |
| **M4 — Submission Polish & Handoff Bundle** | *(working tree -> final audit & commit)* | Audited upstream Dabao `keystore` + Xous `msg.sender.pid()` (read-only) and authored the [keystore access plan](../deferred/KEYSTORE_ACL_PLAN.md), created root [README.md](../../README.md), added portable [scripts/handoff.sh](../../scripts/handoff.sh), updated [docs/LAB_LOG.md](../LAB_LOG.md), and generated this report + `HANDOFF.md`. |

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
  - **2 BLOCKERs:** Corrected `docs/deferred/KEYSTORE_ACL_PLAN.md` `xous-names` `max_conns = Some(1)` behavior and citations (`CheckedHashMap::connect` at `L172-L183`, `Opcode::Lookup` immediate `Err(ServerNotFound)` at `L457-L497` vs. `Opcode::BlockingConnect` indefinite wait in `waiting_connections` at `L293-L321`/`L446-L454`), and logged fresh post-Milestone-3 `./scripts/flash_dabao.sh signet --hw-all --build-only` compile proof (`1,189,376 B`, `0` Signet warnings) in both `docs/archive/OVERNIGHT_REPORT.md` and `docs/LAB_LOG.md`.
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
   - Record all observed `LIVE ON SILICON` outputs (serial banner, `ping`, `berlin_demo.sh --usb`, `verify-log`, and `KILL_SWITCH` test) in [docs/LAB_LOG.md](../LAB_LOG.md) and update [docs/CONTEXT.md](../CONTEXT.md).
