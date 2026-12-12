# Signet ESP32-C6 BLE Bridge (`esp32c6-bridge`)

Standalone bare-metal Rust (`#![no_std]`) BLE 5 GATT radio bridge for Signet Sprint 2, built with `esp-hal` + `esp-radio` + `esp-rtos` (`embassy`) + `trouble-host` on `riscv32imac-unknown-none-elf`.

> **TRUST BOUNDARY:** `UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6`.
> This firmware holds **no signing keys**, performs **no policy or cryptographic approvals**, and treats every incoming BLE payload as untrusted bytes framed into bounded `<= 4096`-byte (`\n`-terminated) NDJSON lines. All signing, risk enforcement, hardware one-way counters, and physical approval remain exclusively inside the CrossBar Dabao (`Baochip-1x` + Xous `signet-vault`).

## Lab check without soldering

**Keep the C6 separate.** Use its own USB data cable and leave the [perfboard expansion header](../docs/HARDWARE_PINOUT.md#expansion-header) empty. Even if the header is installed, leave all four contacts disconnected from the C6, including 3V3. Photograph both sides of the C6 and record its board revision, connector position and antenna location before planning a mount.

1. With the existing diagnostic firmware, power the C6 by USB and close other BLE clients. From the repository root run the following on Linux with BlueZ. Omit `--offline` once if Bleak is not cached.

   ```bash
   bluetoothctl power on
   uv run --offline --with bleak python3 scripts/verify_esp32c6_ble.py
   ```

2. Look for `SCAN name=SIGNET-BLE`, the zero-keys banner and `uart_pending_dabao_pc11_pb3`. Require exit 0 and the final pass across three connections, including a 4096-byte success, a 4097-byte rejection and recovery. Record the date, firmware provenance if known, MTU and result. [Previous standalone proof](../docs/evidence/esp32c6_ble_proof.txt)
3. If scanning times out, check the adapter with `bluetoothctl show`, disconnect any competing central and inspect the boot log below. If several boards advertise, append `--address` with the intended BLE address. Stop on a wrong banner or relay mode. Keep Dabao on USB throughout its own demo.

## Workspace Isolation

`esp32c6-bridge/` is intentionally excluded from the root Cargo workspace (`Cargo.toml`) and owns its own `Cargo.lock` and `rust-toolchain.toml` (`1.100.1`, `riscv32imac-unknown-none-elf`), so offline host/protocol verification (`./scripts/check_all.sh` and `CARGO_NET_OFFLINE=true cargo test --workspace --locked`) stays completely untouched.

## GATT Service & Framing Contract

- **Advertised local name:** `SIGNET-BLE` (connectable, scannable undirected; automatically restarts advertising and clears RX/TX buffers after every client disconnect).
- **Custom Service UUID:** `8e7f1a10-b2c3-4d5e-9f60-7369676e0001` (advertised in scan response).

| Characteristic | UUID | Properties | Contract |
|---|---|---|---|
| **RX** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0002` | `write`, `write-without-response` | Chunked UTF-8 NDJSON input (`<= ATT_MTU - 3`, max single write `248` B; ATT Long Writes rejected with `REQUEST_NOT_SUPPORTED`). Reassembled into lines up to `4096` B including `\n`. |
| **TX** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0003` | `read`, `notify` | Diagnostic replies use `<= 20`-byte notifications. The opt-in UART relay uses negotiated `ATT_MTU - 3`, up to `248` bytes. Cleared on disconnect. |
| **Banner / Status** | `8e7f1a10-b2c3-4d5e-9f60-7369676e0004` | `read` | Static UTF-8 trust-boundary string: `UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6`. |

### Current Stub Mode (Pre-Wiring)

In the default image, `LineFramer` checks UTF-8 validity and `{...}` object framing (not the full `IntentEnvelope v1` schema) and replies over TX Notify with:

```json
{"bridge":"esp32c6-live","status":"uart_pending_dabao_pc11_pb3","zero_keys":true,"seq":1,"rx_bytes":45,"checksum":3161,"note":"UNTRUSTED RADIO BRIDGE — ZERO KEYS ON ESP32-C6"}
```

Lines exceeding `4096` bytes emit `{"bridge":"esp32c6-live","status":"error","error":"frame_exceeds_4096_bytes","zero_keys":true}` once at LF and recover cleanly on the next line.

### Optional UART Relay (Compiled; Pending on Silicon)

`cargo build --release --locked --features uart-relay` builds an experimental UART1 relay instead of diagnostic object replies. The default build still uses diagnostic loopback and does not initialize UART. Both images negotiate a maximum ATT MTU of **251**: the pinned `trouble-host` packet pool has 255 bytes and subtracts the four-byte L2CAP header (`trouble-host-0.6.0/src/host.rs`, `ConnectionManager::new`).

The opt-in image uses **115200 baud, 8 data bits, no parity, 1 stop bit**, with no flow control. Its candidate wiring is C6 **GPIO6 TX → Dabao PB3 RX** and C6 **GPIO7 RX ← Dabao PC11 TX**, plus shared GND and **3.3V logic**. Before considering this connection, check the exact board schematic for GPIO6/7 availability and review both boards’ power and backfeed paths. First prove the isolated C6 relay with a known 3.3 V UART test peer, including fragmented lines, malformed input and disconnect recovery. Keep Dabao detached for that experiment. This build has not been flashed or tested with a UART peer.

Both directions independently assemble at most 4096 bytes including LF. Complete UTF-8 object lines retain their original bytes, whitespace and CRLF; the bridge does not reserialize or sign them. Invalid BLE lines receive diagnostic errors and are never forwarded. Malformed, oversized or hardware-error UART input ends the BLE connection. Disconnect clears both line assemblers, the TX characteristic and the immediately available UART FIFO. A pending Dabao review can outlive a radio connection; host challenge binding and the required signer pin reject stale replies. The relay has bounded buffers and no hardware flow control: sustained unsolicited UART traffic can overflow the hardware FIFO and fail closed. Continuous OLED telemetry throughput is unverified.

**Dabao integration is blocked and remains absent.** Two focused reference checks found:

1. `_refs/dabao/docs/pinout/pins.csv` assigns PC11 to BIO27/QSPI1CLK/SDCLK and PB3 to BIO3/PWM1.3. Neither pin exposes a native UART alternate function. Mapping the existing UDMA UART driver onto these pins would be incorrect.
2. `_refs/xous-core/libs/bao1x-api/src/bio.rs` and `dabao-app/encoder-switch-smoke/src/controls.rs` support separate resource claims and additive pin mapping, but `_refs/` contains no verified BIO UART implementation. The encoder already owns Core0/FIFO0. A new UART would need separate BIO cores/FIFOs, timed TX/RX programs, error handling and a demonstrated Xous FIFO service budget at 11,520 bytes/s (one byte about every 87 μs). Those guarantees have not been established.

There is no `hw-ble-uart` Dabao feature or placeholder driver. Do not select or wire a Dabao relay image until the BIO UART has been implemented and simulated alongside the encoder. USB remains the verified Dabao transport.

### Linux Host Transport (Tested with a Mock Radio)

The host's `BleTransport` uses a persistent isolated `python3 -I` subprocess with Bleak/BlueZ. Install Bleak in the Python environment selected by `PATH`; no package is installed at runtime. The subprocess receives only `PATH` and, when configured, `DBUS_SYSTEM_BUS_ADDRESS`. It checks this GATT service and banner, subscribes before transmitting, and writes conservative 20-byte chunks. Host reads and writes have deadlines and a 4096-byte wire bound. Timeout, disconnect, malformed data or helper failure kills and reaps the helper; a fresh operation creates a fresh connection.

```bash
target/debug/signet-proxy --ble AA:BB:CC:DD:EE:FF ping
target/debug/signet-proxy --ble AA:BB:CC:DD:EE:FF doctor
target/debug/signet-proxy --ble AA:BB:CC:DD:EE:FF hook-claude \
  --expected-pubkey "$SIGNET_DABAO_PUBKEY" --db /tmp/signet-ble-audit.db
```

`--ble` supports `ping`, `doctor`, `hook-claude` and `demo-x402`; it is mutually exclusive with USB. Approvals require `--expected-pubkey` and verify the receipt signature, pin, challenge ID, action digest, requested tier and host expiry. A Pong is unauthenticated liveness information and supplies no signer identity or approval authority. The diagnostic loopback firmware cannot satisfy a Signet Ping or approval. No end-to-end BLE/Dabao receipt has been obtained.

Run the seven subprocess/mock-GATT transport checks with `cargo test -p host-proxy --locked ble_transport::tests`. They exercise the actual helper protocol, fragmented replies, pinned receipt acceptance, pin substitution, foreign challenge binding, unsigned/forged receipts, malformed/oversized frames, disconnect and timeout cleanup.

## Offline preparation

From the repository root, run the scanner tests and nine framing tests. Build the diagnostic image last because both feature sets write the same output path.

```bash
uv run --offline --with bleak python3 -B scripts/test_verify_esp32c6_ble.py
mkdir -p esp32c6-bridge/target
rustc --test esp32c6-bridge/src/framing.rs -o esp32c6-bridge/target/test_c6_framing && esp32c6-bridge/target/test_c6_framing
(cd esp32c6-bridge && cargo build --offline --release --locked --features uart-relay && cargo build --offline --release --locked)
```

## Optional diagnostic firmware recovery

Skip flashing if the lab check passes. For recovery, isolate the C6 as the only connected development board. After safely disconnecting other boards, identify its USB serial link with `ls -l /dev/serial/by-id/`. Set `C6_PORT` to that exact link. The following Bash check ties the Espressif USB identity to the selected port. Confirm the physical board is a C6 as other Espressif models can share this ID.

```bash
check_c6_port() {
    local props
    props=$(udevadm info --query=property --name="${C6_PORT:?Set the C6 serial link first}") &&
        grep -qx 'ID_VENDOR_ID=303a' <<<"$props" &&
        grep -qx 'ID_MODEL_ID=1001' <<<"$props"
}
check_c6_port && ESPFLASH_SKIP_UPDATE_CHECK=true espflash monitor --non-interactive --port "$C6_PORT"
```

The current default build logs `MODE DIAGNOSTIC LOOPBACK` and `SIGNET-BLE advertising; waiting for client` on boot. Exit the monitor before flashing. Only if replacing firmware is intended, rebuild the default image and flash the checked port, then repeat the [lab check](#lab-check-without-soldering).

```bash
(cd esp32c6-bridge && cargo build --offline --release --locked) &&
    check_c6_port &&
    ESPFLASH_SKIP_UPDATE_CHECK=true espflash flash --non-interactive --chip esp32c6 --port "$C6_PORT" \
        esp32c6-bridge/target/riscv32imac-unknown-none-elf/release/esp32c6-bridge
```
