# Signet ESP32-C6 BLE Bridge (`esp32c6-bridge`)

Standalone bare-metal Rust (`#![no_std]`) BLE 5 GATT radio bridge for Signet Sprint 2, built with `esp-hal` + `esp-radio` + `esp-rtos` (`embassy`) + `trouble-host` on `riscv32imac-unknown-none-elf`.

> **TRUST BOUNDARY:** `UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6`.
> This firmware holds **no signing keys**, performs **no policy or cryptographic approvals**, and treats every incoming BLE payload as untrusted bytes framed into bounded `<= 4096`-byte (`\n`-terminated) NDJSON lines. All signing, risk enforcement, hardware one-way counters, and physical approval remain exclusively inside the CrossBar Dabao (`Baochip-1x` + Xous `signet-vault`).

## Workspace Isolation

`esp32c6-bridge/` is intentionally excluded from the root Cargo workspace (`Cargo.toml`) and owns its own `Cargo.lock` and `rust-toolchain.toml` (`1.100.1`, `riscv32imac-unknown-none-elf`), so offline host/protocol verification (`./scripts/check_all.sh` and `CARGO_NET_OFFLINE=true cargo test --workspace --locked`) stays completely untouched.

## GATT Service & Framing Contract

- **Advertised local name:** `SIGNET-BLE` (connectable, scannable undirected; automatically restarts advertising and clears RX/TX buffers after every client disconnect).
- **Custom Service UUID:** `8e7f1a10-b2c3-4d5e-9f60-7369676e0001` (advertised in scan response).

| Characteristic | UUID | Properties | Contract |
|---|---|---|---|
| **RX** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0002` | `write`, `write-without-response` | Chunked UTF-8 NDJSON input (`<= ATT_MTU - 3`, max single write `252` B; ATT Long Writes rejected with `REQUEST_NOT_SUPPORTED`). Reassembled into lines up to `4096` B including `\n`. |
| **TX** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0003` | `read`, `notify` | Diagnostic NDJSON replies chunked into `<= 20`-byte notifications so every ATT MTU (`>= 23`) receives complete `\n`-terminated frames. Cleared on disconnect. |
| **Banner / Status** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0004` | `read` | Static UTF-8 trust-boundary string: `UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6`. |

### Current Stub Mode (Pre-Wiring)

Until post-Berlin physical UART wiring to Dabao's reserved 3.3V header pins (`PC11` Pin 4 / `PB3` Pin 32; see [../docs/HARDWARE_PINOUT.md](../docs/HARDWARE_PINOUT.md)), `LineFramer` checks UTF-8 validity and `{...}` object framing (not the full `IntentEnvelope v1` schema) and replies over TX Notify with:

```json
{"bridge":"esp32c6-live","status":"uart_pending_dabao_pc11_pb3","zero_keys":true,"seq":1,"rx_bytes":45,"checksum":3161,"note":"UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6"}
```

Lines exceeding `4096` bytes emit `{"bridge":"esp32c6-live","status":"error","error":"frame_exceeds_4096_bytes","zero_keys":true}` once at LF and recover cleanly on the next line.

## Build, Unit Test, Flash & Live BLE Verification

1. **Run pure-Rust host framing unit tests (6 tests):**
   ```bash
   rustc --test esp32c6-bridge/src/framing.rs -o /tmp/test_c6_framing && /tmp/test_c6_framing && rm -f /tmp/test_c6_framing
   ```
2. **Build release firmware (`riscv32imac-unknown-none-elf`):**
   ```bash
   (cd esp32c6-bridge && cargo build --release --locked)
   ```
3. **Verify attached USB device is Espressif `303a:1001` (NEVER Dabao `1d50:*`) and flash:**
   ```bash
   lsusb -d 303a:1001
   ESPFLASH_SKIP_UPDATE_CHECK=true espflash flash --non-interactive --chip esp32c6 --port /dev/ttyACM0 \
     esp32c6-bridge/target/riscv32imac-unknown-none-elf/release/esp32c6-bridge
   ```
4. **Capture live boot log:**
   ```bash
   timeout 12 env ESPFLASH_SKIP_UPDATE_CHECK=true espflash monitor --non-interactive --port /dev/ttyACM0
   ```
5. **Run live host-to-ESP32-C6 BLE GATT round-trip verification:**
   ```bash
   bluetoothctl power on
   uv run --with bleak python3 scripts/verify_esp32c6_ble.py
   ```
   Verified live silicon transcript is recorded in [../docs/evidence/esp32c6_ble_proof.txt](../docs/evidence/esp32c6_ble_proof.txt).
