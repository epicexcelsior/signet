# Signet Session Digest — Dec 8–9, 2026

## Sprint 1 Silicon Gate PASSED — 2026-12-09 PM

CrossBar Dabao `HMV91R` passed `bench-all-smoke` Steps 3+4 on the unified 830-point breadboard and `signet --hw-all` Step 5 over USB-C on 2026-12-09. Steps 1+2 were already live-verified. The gate pass leaves perfboard transfer/post-solder checks and the integrated mid-prompt `PC8` override pending. [Canonical silicon evidence](LAB_LOG.md), [Current scope](CONTEXT.md#active-stage-gate)

## `LIVE ON SILICON`

| Step | Observed result |
|---|---|
| 1 — Bare Dabao | `HMV91R` (`boot1` `1d50:6196` + Xous `1d50:6197`) passed USB-C boot and console checks on 2026-12-07. |
| 2 — OLED | Yellow 2.42" `JOY-IT COM-OLED2.42` SSD1309 on SPI2 (`PC0`/`PC1`/`PC2`/`PC3` + `PC12` RST) passed on the isolated rig (2026-12-07) and unified breadboard (2026-12-08). |
| 3+4 — `bench-all-smoke` | PASS (2026-12-09): `BTN_OK` (`PC7`) tap/hold, `BTN_DENY` (`PB1`), `PIEZO` (`PB2`) confirm/danger chimes, BIO Core 0 `ENC_A`/`ENC_B` (`PC10`/`PC9`) CW/CCW detents, and fail-closed `PC8` `KILL_SWITCH`/`ARMED`. |
| 5 — `signet --hw-all` | PASS (2026-12-09): live `ping` and `./scripts/berlin_demo.sh --usb /dev/ttyACM0`; Row 1 `tool_call` (`git push --force origin main`) OLED + `PB1` T3 DENY, remote SHA unchanged; Row 2 `/api/quote` `$0.05` USDC T0 ALLOW with a 65-byte EIP-3009 secp256k1 signature and hardware OWC slot `128` `0 → 5` ticks; Row 3 `/api/trap` `$45.00` USDC T3 DENY. `verify-log` verified all 3 signed rows and rejected a 1-byte tampered copy. |

Hardware-provisioned compressed secp256k1 public key: `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b` (RRAM app key `140`, absolute slot `524`). Post-demo ping reported `$0.050000` spent: slot `128` has `95/100` autonomous ticks remaining (`$0.95` / `19` more `$0.05` runs). Rehearse with `./scripts/berlin_demo.sh --sim`; rotate to an unused slot in `129..=255` with a matching `policy_epoch` increment when needed. [OWC budget](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)

Live integration exposed and fixed the `signet-comms` HAL startup race and stranded binary RX frames (blocking HAL wait + newline-based receive). Host 32-byte writes with a 5 ms gap mitigate the upstream single-buffer USB RX overwrite race. Linux stale `1d50:6196` enumeration recovery is recorded with the remaining permanent fixes in the [resilience backlog](RESILIENCE_TODO.md).

## `COMPILED / SIMULATED`

| Layer | Result |
|---|---|
| Shared protocol and policy | 12/12 golden-vector tests passed within `cargo test --workspace --locked`. The earlier `cargo check -p signet-proto --no-default-features --features alloc --target riscv32imac-unknown-none-elf` also passed. |
| Host proxy & USB-CDC transport | PM gate verification: `cargo test --workspace --locked` passed **38/38** tests (`1` host unit + `25` host integration including `9` Linux PTY USB-CDC loopback tests + `12` protocol). `cargo clippy --workspace --all-targets --locked -- -D warnings` and `cargo fmt --all -- --check` passed. |
| BIO RTL | Verilator loaded 69 words from the 274-byte `quad_encoder.bin`. At 700 MHz fabric clock / 10 MHz sampling quantum, both `debounce_samples = 4` and `debounce_samples = 1` runs drained exact `[+1, +1, -1]` with adversarial two-bit jumps. [BIO evidence](bio_sim_proof.txt) |
| Dabao Xous UF2 images | All 5 targets previously passed `./scripts/flash_dabao.sh <target> --build-only` with 0 Signet warnings. PM gate verification reran `./scripts/flash_dabao.sh signet --hw-all --build-only`: PASS (`apps.uf2` `1.2M`, `_refs/xous-core` clean). Earlier hosted smoke unit tests passed (`button_state` 2/2, encoder state 3/3). |

## Approval flow

The host builds a v1 challenge from a Claude `PreToolUse` request or an x402 payment intent and sends `Ping` -> `Pong` -> `Challenge` over `/dev/ttyACM0` (via `UsbSerialTransport`) or the local simulator (`MockTuiTransport`). On Dabao, `signet-comms` parses bounded NDJSON and forwards via Xous IPC to MMU-isolated `signet-vault`, which verifies the fresh 3-second heartbeat, computes EIP-3009 digests from raw fields, drives the physical OLED + buttons + piezo + BIO Core 0 encoder + fail-closed `PC8` stop-switch, commits spend ticks at OWC offset `128`, and signs with the secp256k1 key at app index `140` (physical slot `524`). The host proxy verifies the receipt signature + pinned pubkey and appends to the hash-chained SQLite audit log. [Architecture decisions](ADR.md)

## `PENDING ON SILICON` and parked work

1. Transfer the verified circuit to perfboard and verify post-solder USB communication with `ping --usb /dev/ttyACM0`. [Perfboard guide](PERFBOARD_GUIDE.md)
2. Physically test `PC8` mid-prompt `KILL_SWITCH` override on `signet --hw-all`; the passing smoke-test transitions do not establish this integrated behavior.

Upstream keystore per-PID/per-slot ACLs remain a Sprint 1b/2 hardening item. Developer-mode key extraction and side-channel limits remain unchanged. [Threat model](THREAT_MODEL.md). Sprint 2 scope (`ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`) remains parked after the gate pass. [Active stage gate](CONTEXT.md#active-stage-gate), [Pinout and bring-up](HARDWARE_PINOUT.md#monday-bring-up)
