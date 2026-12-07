# Signet Session Digest — Dec 7, 2026

## Live Step 2 Hardware PASS & Overnight Steps 3–5 Readiness

Live bring-up on CrossBar Dabao (`HMV91R`, Stepping `A0`) passed Step 1 (bare USB + `dabao-console`) and Step 2 (yellow 2.42" `JOY-IT COM-OLED2.42` SSD1309 on 4-wire SPI2 displaying animated `SIGNET` splash + ~14 FPS wave). Overnight engineering then completed the real Unix/Linux `UsbSerialTransport` + PTY loopback test suite, extracted the shared `signet-oled` driver, built isolated Step 3 (`buttons-piezo-smoke`) and Step 4 (`encoder-switch-smoke`) apps, wired live `hw-oled` & `hw-controls` into `signet-vault`, generated annotated photo wiring guides for Steps 3 and 4, and added the safe `./scripts/flash_dabao.sh` helper and `.agents/skills/signet-dabao-bringup/SKILL.md` runbook. The upstream Dabao keystore caller-ACL limitation remains documented as a Sprint 1b/2 hardening target. [Protocol](PROTOCOL.md), [Threat model](THREAT_MODEL.md)

## Verification

| Layer | Result |
|---|---|
| Shared protocol and policy | `cargo test -p signet-proto` passed 12/12 golden-vector tests. `cargo check -p signet-proto --no-default-features --features alloc --target riscv32imac-unknown-none-elf` passed. |
| Host proxy & USB-CDC transport | `cargo test --workspace` passed **37/37** tests (`1` host unit + `24` host integration including `9` Linux PTY USB-CDC loopback tests + `12` protocol). `clippy -D warnings` and `rustfmt --check` passed. `signet-proxy ping --usb`, `hook-claude --usb`, and `demo-x402 --usb` are wired end-to-end. |
| BIO RTL | Verilator loaded 69 words from the 274-byte `quad_encoder.bin`. At 700 MHz fabric clock / 10 MHz sampling quantum, both `debounce_samples = 4` and `debounce_samples = 1` runs drained exact `[+1, +1, -1]` with adversarial two-bit jumps. [BIO evidence](bio_sim_proof.txt) |
| Dabao Xous UF2 images | Live Step 2 PASS on hardware (`oled-smoke`). All 4 targets compile cleanly via `./scripts/flash_dabao.sh <target> --build-only` (`cargo +1.100.1`, 0 Signet warnings): `oled-smoke` (`242K`), `buttons-piezo-smoke` (`226K`), `encoder-switch-smoke` (`274K`), and integrated `signet --hw-all` (`1.2M`). Hosted unit tests pass (`3/3` in `signet-vault`, `2/2` in `button_state`). |

## Approval flow

The host builds a v1 challenge from a Claude `PreToolUse` request or an x402 payment intent and sends `Ping` -> `Pong` -> `Challenge` over `/dev/ttyACM0` (via `UsbSerialTransport`) or the local simulator (`MockTuiTransport`). On Dabao, `signet-comms` parses bounded NDJSON and forwards via Xous IPC to MMU-isolated `signet-vault`, which verifies the fresh 3-second heartbeat, computes EIP-3009 digests from raw fields, drives the physical OLED + buttons + piezo + BIO Core 0 encoder + fail-closed `PC8` stop-switch, commits spend ticks at OWC offset `128`, and signs with the secp256k1 key at app index `140` (physical slot `524`). The host proxy verifies the receipt signature + pinned pubkey and appends to the hash-chained SQLite audit log. [Architecture decisions](ADR.md)

## Remaining Bench Steps (Tue Dec 8 – Wed Dec 9)

1. **Step 3 (Tue AM):** Wire OK (`PC7`), DENY (`PB1`), and piezo (`PB2`) per [step3-buttons-piezo-wiring.png](hardware_photos/step3-buttons-piezo-wiring.png), run `./scripts/flash_dabao.sh buttons-piezo-smoke`, press `PROG`, and verify events + chirps with `python3 scripts/serial_peek.py --seconds 10`.
2. **Step 4 (Tue PM):** Wire ALPS encoder (`PC10`/`PC9`/`GND`) and red stop-switch (`PC8`/`GND`) per [step4-encoder-switch-wiring.png](hardware_photos/step4-encoder-switch-wiring.png), run `./scripts/flash_dabao.sh encoder-switch-smoke`, press `PROG`, and verify BIO detents + `ARMED`/`KILL_SWITCH` edges.
3. **Step 5 (Wed):** Reconnect all verified peripherals, run `./scripts/flash_dabao.sh signet --hw-all`, verify `signet-proxy ping --usb /dev/ttyACM0`, and run end-to-end Claude Code hook + `$45` x402 trap + `verify-log`. [Pinout and bring-up](HARDWARE_PINOUT.md#monday-bring-up)
