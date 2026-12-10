# Signet Resilience & Long-Term Hardening TODO

Concrete engineering backlog captured directly from live CrossBar Dabao (`HMV91R`) silicon bring-up failures (2026-12-07 to 2026-12-09). Every item pairs the **observed silicon failure**, its **verified root cause**, the **current Sprint 1 mitigation**, and the **permanent long-term fix**.

---

## P0 — Upstream Xous & USB-CDC Transport Reliability

### 1. Upstream `usb-bao1x` 64-Byte `serial_rx` Overwrite Race
- **Observed failure:** 42-byte `Ping` frames always succeeded over `/dev/ttyACM0`, while ~350-byte `Challenge` frames silently vanished and timed out on the host without lighting the OLED.
- **Root cause (`_refs/xous-core/services/usb-bao1x/src/hw.rs:54,333`):** The USB IRQ handler reads each 64-byte High-Speed bulk OUT packet into a **single shared buffer** `usb.serial_rx: [u8; 64]` and posts `Opcode::IrqSerialRx`. Back-to-back USB packets overwrite `usb.serial_rx` before the userspace `usb-bao1x` main loop drains it into `serial_buf`, corrupting multi-packet JSON frames.
- **Current Sprint 1 mitigation:** Host pacing in [crates/host-proxy/src/transport.rs](../../crates/host-proxy/src/transport.rs) (`write_all_deadline` sends `<=32`-byte chunks with a `5 ms` inter-chunk gap) + `usb.serial_wait_ascii(Some('\n'))` in [dabao-app/signet-comms/src/main.rs](../../dabao-app/signet-comms/src/main.rs).
- **Permanent TODO:**
  - [ ] Patch `usb-bao1x` (upstream PR to `betrusted-io/xous-core`) to replace the single 64-byte `serial_rx` array with a lock-free SPSC ring buffer (e.g. 4–8 KiB fixed ring, matching `hid_packet: VecDeque` on line 356) drained atomically by `Opcode::IrqSerialRx`.
  - [ ] Fix `Opcode::SerialHookBinary` / `Opcode::SerialHookAscii` in `usb-bao1x/src/main.rs` so registering a listener immediately returns already-queued bytes in `serial_buf` instead of blocking until the next `IrqSerialRx` (and fix the empty-slice panic in `SerialFlush` line 751).
  - [ ] Once upstream ring buffering lands, remove the 5 ms host chunk-pacing workaround (or make it configurable via `--usb-pace-ms`).

### 2. Linux xHCI `boot1` (`1d50:6196`) → Xous (`1d50:6197`) Stale Enumeration
- **Observed failure:** Pressing `PROG` booted Xous cleanly (OLED showed `ARMED`), yet Linux xHCI kept the port wedged on stale `1d50:6196` (`boot1`) so `/dev/ttyACM0` timed out on every host command.
- **Root cause:** `boot1` (`PC13` SE0 disconnect pulse = 20 ms in `bao1x-boot/boot1/src/repl.rs:152-153`) is too short for some Linux xHCI controllers to observe a bus disconnect/reconnect.
- **Current Sprint 1 mitigation:** Automated stale-`1d50:6196` detection and port-reset preflight in [scripts/berlin_demo.sh](../../scripts/berlin_demo.sh) + documented manual recovery (`sudo usbreset 1d50:6196` or `udisksctl mount -b /dev/sda1 || true`) in [SKILL.md](../../.agents/skills/signet-dabao-bringup/SKILL.md).
- **Permanent TODO:**
  - [ ] Ship a Linux `udev` rule (`99-signet-dabao.rules`) creating a deterministic `/dev/signet-dabao` symlink for `1d50:6197` (avoiding shifting `/dev/ttyACM0`/`ttyACM1` names across hubs/replugs) and granting `dialout`/`plugdev` non-root `USBDEVFS_RESET` access on `1d50:6196`.
  - [ ] Add `1d50:6196` detection directly inside `signet-proxy`'s `UsbSerialTransport` error path (read `/sys/class/tty/<dev>/device/../idProduct` on Linux) so even raw `signet-proxy ping` or `hook-claude` immediately prints `"Dabao is still enumerated as 1d50:6196 (boot1); press PROG or reset USB"` instead of a generic timeout.
  - [ ] Propose/verify a longer USB D+ pull-up disconnect window (`>= 100 ms`) in upstream `boot1` / `usb-bao1x` init.

### 3. Xous HAL Startup Race (`SERVER_NAME_BAO1X_HAL` Non-Blocking Lookup)
- **Observed failure:** Detached Dabao apps silently died on boot with `ServerNotFound` before drawing a single OLED pixel or emitting USB serial output whenever they raced ahead of PID 7 (`bao1x-hal-service`).
- **Root cause (`_refs/xous-core/services/bao1x-hal-service/src/lib.rs`):** Upstream `Hal::new()`, `IoxHal::new()`, `UdmaGlobal::new()`, and `ClockManager::new()` call non-blocking `XousNames::request_connection(...)`.
- **Current Sprint 1 mitigation:** Blocking `request_connection_blocking(SERVER_NAME_BAO1X_HAL)` before HAL/IOX/OLED initialization in `signet-oled`, `signet-vault`, `signet-comms`, and all smoke apps.
- **Permanent TODO:**
  - [ ] Add a CI static check (`grep`/clippy check) that fails if any `dabao-app/` crate calls `Hal::new()`, `IoxHal::new()`, `UdmaGlobal::new()`, or `ClockManager::new()` without going through a shared `signet-hal::init_dabao_hal()` barrier.
  - [ ] Propose upstream `bao1x-hal-service` constructors switch to `request_connection_blocking` (matching `Keystore::new` and `UsbHid::new`).

---

## P1 — Protocol, Observability & Host Resilience

### 4. On-Screen Diagnostics & USB Link Telemetry on OLED
- **Observed failure:** When a `Challenge` was dropped in `signet-comms`, the OLED stayed quietly on `ARMED`, giving zero visual clue whether USB was unconfigured, a frame was malformed, or IPC failed.
- **Permanent TODO:**
  - [ ] Render a compact status footer on the OLED idle screen (`USB:OK` vs `USB:WAIT`, plus counters for `RX` frames and `DROP` errors passed via lightweight IPC from `signet-comms` to `signet-vault`).
  - [ ] Emit a distinct short fault chirp / OLED toast if `signet-comms` drops a malformed or oversized frame (rate-limited so a noisy host cannot spam the display).

### 5. Framing Hardening & Transport-Layer Framing (`v2` Protocol)
- **Permanent TODO:**
  - [ ] Evaluate moving Signet's wire transport from CDC-ACM text lines to **USB HID Vendor/Raw reports** (64-byte framed packets with sequence number + CRC32) or adding an explicit `NACK` frame for malformed JSON/CRC errors, while keeping **strict fail-closed semantics** (never auto-retrying `Challenge` frames that could double-spend hardware OWC ticks).
  - [ ] Add a `signet-proxy doctor --usb /dev/ttyACM0` subcommand that checks USB VID:PID (`1d50:6197` vs `1d50:6196`), `dialout` permissions, `ping` latency, hardware pubkey match, armed toggle state, and remaining OWC ticks in one command.

### 6. Keystore Caller Isolation & OWC Epoch Rotation
- **Permanent TODO:**
  - [ ] Implement the upstream `keystore` caller-gate + connection-limit patch specified in [KEYSTORE_ACL_PLAN.md](KEYSTORE_ACL_PLAN.md) so only `signet-vault` can access key slot `140` and OWC slot `128..=255`.
  - [ ] Add a documented/scripted `policy_epoch` + `SIGNET_SPEND_OWC_OFFSET` rotation check so approaching the `100`-tick (`$1.00`) slot ceiling warns operators cleanly before call #21 escalates all `T0` calls to `T3`.

---

## P2 — Physical Hardware & Travel Durability

### 7. Breadboard Fragility & Wire Detachment
- **Observed failure:** Jumper wires shifted on the 830-point breadboard during handling (OLED pins bunched on Pins 5–8; missing shared `GND` bridge to the blue `−` rail).
- **Current Sprint 1 mitigation:** Mirror-safe solder transfer guide with female sockets and 5-point unpowered multimeter check in [PERFBOARD_GUIDE.md](../PERFBOARD_GUIDE.md).
- **Permanent TODO:**
  - [ ] Complete perfboard transfer with female headers (`2×16` Dabao flush on left edge, `1×20` removable OLED socket, flexible silicone leads for ALPS encoder and red toggle, parked `1×4` Sprint 2 header).
  - [ ] Sprint 2: Design a 2-layer KiCad carrier PCB + 3D-printed enclosure with captive strain relief for USB-C, recessed `KILL_SWITCH` guard, and captive panel-mount encoder nut.
