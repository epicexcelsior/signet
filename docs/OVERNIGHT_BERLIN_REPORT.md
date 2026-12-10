# Signet Overnight Dual-Track Berlin Report

- **Date (UTC):** `2026-12-10`
- **Branch:** `feat/berlin-cockpit-and-c6` (branched from clean `master` `602f0b8`; **not merged to `master`** — ready for morning review)
- **Guardrail Compliance:**
  - **Zero Dabao touches:** `git diff --exit-code 602f0b8..HEAD -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/` exited **`0`**. No `/run/media/*` writes and zero `1d50:*` USB access. 100% wire-compatible with already-flashed `signet --hw-all` over `IntentEnvelope v1` NDJSON.
  - **Zero personal config edits:** `~/.claude`, `~/.codex`, `~/.ssh`, and `~/.gitconfig` untouched. All demo sandboxes, bare Git remotes, Solana keypairs, and audit DBs live strictly under isolated `/tmp/signet-playground*` directories.
  - **Strict priority order enforced:** Track 1 (Milestones 1 & 2) passed all tests, independent audits, fixes, and `./scripts/check_all.sh` and were committed (`4d79ee2`, `c3a2ba9`) **before** starting Track 2 (Milestone 3, `0d4cede`).

---

## Executive Summary of Delivered Milestones

### Track 1 — Milestone 1: Reusable Kernel Sandbox (`bwrap`) + Git, Solana & MCP Gateways (`4d79ee2`)
- **Kernel Sandbox & Reset (`sandbox.rs`, `playground.rs`, `scripts/signet-run.sh`):**
  - Real Linux `bubblewrap` isolation (`--unshare-net`, `--unshare-pid`, `--die-with-parent`, read-only root OS, empty `$HOME` + empty tmpfs overlays hiding `~/.ssh`, `~/.aws`, `~/.config/solana`, private `/tmp`, top-level `.env`/`.env.*` masked with `/dev/null`, writable `/workspace`, and private `sock/` directory exposing only `gateway.sock`). Clear apt/dnf/pacman install error when `bwrap` is absent; zero unsandboxed fallback.
  - `<1s` `signet-proxy reset-playground` (measured ~54 ms) recreates fresh bare Git remote, diverged scratch working tree, isolated `0600` out-of-sandbox Solana Devnet Ed25519 keypair, simulator key, and SQLite audit DB under `/tmp`.
- **Hard Out-of-Sandbox Gateways (`gateway.rs`, `git_gate.rs`, `solana_gate.rs`, `mcp_proxy.rs`):**
  - `git-gate`: Enforces server-side T2/T3 classification, copies objects via descriptor-anchored `O_NOFOLLOW` paths into a private bare staging repo (immune to agent `.git/config`/hooks/symlinks), verifies secp256k1 `SignedReceipt` + signer pin + challenge ID + action digest + expiry + durable audit consumption, and pushes only the exact reviewed commit SHA.
  - `solana-gate`: Holds out-of-sandbox Ed25519 keypair (`ed25519-dalek`), parses exact decimal SOL/USDC amounts without float rounding, binds all transfer fields into `IntentEnvelope v1`, verifies Dabao's secp256k1 receipt + pin before loading the keypair, builds & self-verifies real Solana Legacy Transactions (SystemProgram Transfer / SPL Token `TransferChecked` with derived ATAs), offline by default with opt-in `--broadcast-devnet`. Honestly documented in [THREAT_MODEL.md](THREAT_MODEL.md) as a hardware-gated host signer until native Baochip Ed25519 signing lands.
  - `mcp-proxy`: Universal bidirectional stdio JSON-RPC 2.0 firewall gating `run_shell`, `git_push`, `send_payment`, `delete_*`, and aliases; fails closed with zero bytes forwarded on denial, tamper, timeout, or `KILL_SWITCH`.
- **Automated Proofs:** Real kernel `bwrap` secret/network/direct-push isolation tests, unsigned/tampered/wrong-pubkey receipt rejections, and `KILL_SWITCH` blocking across BOTH `MockTuiTransport` and Linux PTY USB-CDC loopback.

### Track 1 — Milestone 2: "Signet Mission Control" Visual Funnel (`c3a2ba9`)
- **Pure-std HTTP/1.1 + SSE Server (`cockpit.rs`) & Embedded UI (`cockpit_ui.html`):**
  - `signet-proxy serve --port 8787 [--sim | --usb <PATH> --expected-pubkey <HEX>] [--playground <DIR>]` — zero npm/webpack bloat, zero new Cargo crates, 100% offline self-contained Cockpit Instrument aesthetic (matte charcoal, high-contrast amber/yellow OLED telemetry, crimson alerts, monospace).
  - **Left Panel:** All 5 live triggers (Safe `$0.05` x402 Quote, Hostile Lie Attack, Rogue `git push --force origin main`, Rogue Solana Transfer, Direct Bypass Attempt inside real `bwrap`), custom bounded `bwrap` command bar, and 1-click Reset Playground.
  - **Center Panel:** Live 5-stage Baochip-1x pipeline (`Untrusted Host` -> `USB-C NDJSON` -> `Xous MMU Wall` -> `Hardware OWC Slot 128 Meter $X.XX / $1.00` -> `Device State`), yellow-on-black simulated 128×64 SSD1309 OLED screen, dynamic discrepancy banner (`HOST CLAIMED: T0 SAFE` vs `DABAO SILICON OVERRIDE: T3 ($45.00)` / actual quota amount), interactive `--sim` controls (`Scroll`, `OK`, `HOLD OK`, `DENY`, `STEER`, `STOP Toggle`), and clear `--usb` physical Dabao guidance (simulator mutations rejected with `409 Conflict` in USB mode).
  - **Right Panel:** Live Git remote HEAD SHA (`PROTECTED / UNCHANGED` vs `UPDATED`), Solana/x402 settlement status, receipt hex + verified signer pubkey, hash-chained audit table, and **"Simulate 1-Byte DB Tamper"** (creates an exclusive private temp copy, flips 1 byte, displays real `verify-log` rejection while keeping live `audit.db` intact).
- **Automated & Live Browser Proofs:** 21 HTTP/SSE/JS integration tests + deterministic STOP-latch unit test + live Orca browser verification (quote, hostile DENY, 21st-quote `$1.00` quota escalation banner, XSS literal text safety, stale-revision rejection, zero external resources).

### Track 2 — Milestone 3: Standalone Live-Silicon ESP32-C6 BLE Bridge (`0d4cede`)
- **Isolated Bare-Metal Crate (`esp32c6-bridge/`):** Excluded in root `Cargo.toml` with its own `[workspace]`, `Cargo.lock`, `rust-toolchain.toml` (`1.100.1`), and `[profile.dev.package.esp-radio] opt-level = 3`. Uses `esp-hal 1.1.1` + `esp-radio 0.18.0` + `esp-rtos 0.3.0` (`embassy`) + `trouble-host 0.6.0`.
- **Live Silicon Verification (`LIVE ON SILICON`, 2026-12-10):**
  - Attached board verified as Espressif `303a:1001` (`/dev/ttyACM0`, `esp32c6 rev v0.2`, `4MB` flash, MAC `10:bd:a3:ac:96:a0`; zero Dabao `1d50:*` attached).
  - Flashed via `espflash 4.7.0` (`471,760` bytes / `11.43%`), booted with zero panics, advertised `SIGNET-BLE` (`D0:BD:A3:AC:96:A0`, `-50 dBm`) with trust-boundary banner `UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6`.
  - Automated live Linux `bleak` round-trip (`scripts/verify_esp32c6_ble.py`) passed `exit_code=0` at negotiated `mtu=251`: exact banner match, pre-CCCD RX write, `ping`, multi-chunk `challenge`, single-chunk `248` B max-MTU write, exact `4,096` B wire limit, `4,097` B & `5,011` B overflow rejections + recovery, invalid UTF-8/non-object rejections, CRLF + write-without-response, TX clear across disconnect, and 3 consecutive connect/disconnect/re-advertise cycles. Transcript: [esp32c6_ble_proof.txt](esp32c6_ble_proof.txt).

---

## Hostile Auditor / Independent Review Catches & Fixes

| Milestone | Reviewer / Auditor | Confirmed Catches | Fix & Regression Evidence |
|---|---|---|---|
| **M1** | Codex `gpt-6.1-sol` `xhigh` (`ctx_e3e8171ba910`) | 4 P2 + 1 P3 + 1 compat limit: (1) Git global options (`-C`, `--no-pager`) downgraded force-push to T2; (2) MCP upstream exit/malformed relay hung while agent stdin remained open; (3) MCP nonzero child exit status was discarded; (4) Solana `--broadcast-devnet` needed pre-approval validation and signed-tx recovery JSON on RPC failure; (5) JSON-RPC invalid `id` normalization, notification reply suppression, standard error codes (`-32700`/`-32600`/`-32602`); (6) large 4,000-char MCP commands exceeded Dabao's 4,096 B USB frame. | Fixed all 6 + fork-inherited `flock` ownership race exposed during verification; added **12 regression tests** in `crates/host-proxy/tests/audit_fixes.rs`. All pass (`76/76` at M1 commit). |
| **M2** | Codex `gpt-6.1-sol` `xhigh` (`ctx_8f2ec7f636f1`) | 5 P2 + 1 P3 (`R1`–`R6`): (R1) fixed `tampered_audit.db` copy could truncate live `audit.db` if hard-link aliased; (R2) rapid `OK -> STOP -> re-arm` race before commit could lose STOP cancellation; (R3) `/api/sandbox/exec` pipeline status ignored nonzero exit and reused stale prior receipt; (R4) 21st `$0.05` quote (`CumulativeQuotaExceeded`) showed hardcoded `$45.00` discrepancy banner; (R5) delayed pre-reconnect POST response could freeze telemetry after server restart; (R6) query strings caused 404 on valid routes. | Fixed all 6: exclusive mode-0600 tamper copy in private mode-0700 tempdir, per-prompt `cancelled_by_stop` latch, per-action completion state, structured amount/reason dynamic banner, unique `server_id` + client `connGen`, query-stripped routing. Added **8 regression tests** (1 unit + 7 integration incl. JS DOM tests) + live browser screenshot check. All pass (`98/98`). |
| **M3** | Independent Read-Only Hostile Auditor (`98c3f9df`) | 2 P1 + 5 P2 + 1 P3: (P1-1) `default-packet-pool-mtu-255` negotiates `ATT_MTU = 251` (`248` B legal writes) vs `Vec<u8, 244>`, and error return before HCI `DisconnectionComplete` risked wedging advertising; (P1-2) local `/home/...` paths & unrelated laptop USB devices in initial proof file + Bleak MTU warning; (P2-1/2) missing `esp32c6-bridge/README.md` and `rustc --test` instructions; (P2-3) ATT Long Writes silently ignored; (P2-4/5) missing pre-CCCD, max-MTU write, exact banner, scan-UUID assertions & disconnect guard in notify loop; (P3-1) stale TX characteristic bytes across clients. | Fixed all: `MAX_RX_WRITE_BYTES = 252`, explicit `INVALID_ATTRIBUTE_VALUE_LENGTH` & `REQUEST_NOT_SUPPORTED` rejections, drain `DisconnectionComplete` before re-advertising, clear TX on disconnect, added `esp32c6-bridge/README.md`, sanitized LF-only proof, strengthened `scripts/verify_esp32c6_ble.py`, reflashed live ESP32-C6 and proved `mtu=251` + `248` B single write + pre-CCCD + TX clear on real silicon! |

---

## Live Silicon vs. Compiled / Simulated Split

| Category | Verified Evidence |
|---|---|
| **`LIVE ON SILICON`** | • Dabao `HMV91R` Steps 1–5 (`oled-smoke`, `bench-all-smoke`, `signet --hw-all` over `/dev/ttyACM0`, hardware OWC slot `128` `0 -> 5` ticks, `95/100` autonomous ticks remaining; verified 2026-12-09, untouched tonight).<br>• Standalone ESP32-C6 (`esp32c6 rev v0.2`, `303a:1001`, `/dev/ttyACM0`, BLE `D0:BD:A3:AC:96:A0`, `mtu=251`): flashed, zero-panic boot, full live Linux `bleak` GATT round-trip proof (`exit_code=0`, 2026-12-10). |
| **`COMPILED / SIMULATED`** | • `CARGO_NET_OFFLINE=true cargo test --workspace --locked`: **98 passed / 0 failed / 0 ignored** (5 host unit + 12 audit-fix + 21 cockpit HTTP/SSE/JS + 29 end-to-end incl. 13 PTY loopback + 19 sandbox/gateway incl. 4 real `bwrap` kernel tests + 12 `signet-proto` vectors).<br>• `CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings`: exit **0**.<br>• `cargo fmt --all -- --check`: exit **0**.<br>• `./scripts/check_all.sh` (all 8 stages): exit **0**.<br>• `cargo build --release -p host-proxy --bin signet-proxy`: exit **0**.<br>• `rustc --test esp32c6-bridge/src/framing.rs`: **6/6 passed**, exit **0**.<br>• `(cd esp32c6-bridge && cargo fmt --check && cargo build --release --locked)`: exit **0**. |
| **`PENDING ON SILICON`** | • Dabao perfboard transfer + post-solder `doctor --usb /dev/ttyACM0` and `serve --usb /dev/ttyACM0`.<br>• Dabao physical mid-prompt `PC8` `KILL_SWITCH` override on `signet --hw-all`.<br>• Post-Berlin Sprint 2 physical 3.3V UART wiring between ESP32-C6 and Dabao reserved pins `PC11`/`PB3`.<br>• Native Baochip Ed25519 signing and live Solana Devnet broadcast (intentionally offline by default). |

---

## 2-Minute Morning Berlin Review & Launch Checklist

### 1. Review commits & verify offline gates (~30s)
```bash
git checkout feat/berlin-cockpit-and-c6
git log --oneline master..HEAD
git diff --stat master..HEAD -- dabao-app/ crates/signet-proto/ docs/HARDWARE_PINOUT.md _refs/
./scripts/check_all.sh
```

### 2. Merge to `master` & push (only after your review!)
```bash
git checkout master
git merge --ff-only feat/berlin-cockpit-and-c6
git push origin master
git branch -d feat/berlin-cockpit-and-c6
```

### 3. Dry-run Mission Control on the train (simulator mode — zero OWC ticks!)
```bash
./target/release/signet-proxy serve --port 8787 --sim
# Open http://127.0.0.1:8787 in your browser
```

### 4. Launch Live Mission Control with CrossBar Dabao in Berlin
*(Verify `BAOCHIP` is unmounted and Dabao OLED shows `ARMED`; `95/100` autonomous OWC ticks remain on `HMV91R` slot `128`.)*
```bash
./target/release/signet-proxy doctor --usb /dev/ttyACM0
./target/release/signet-proxy serve --port 8787 \
  --usb /dev/ttyACM0 \
  --expected-pubkey 02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b
# Open http://127.0.0.1:8787 in your browser
```
