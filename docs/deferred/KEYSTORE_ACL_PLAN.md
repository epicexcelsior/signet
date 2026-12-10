# Dabao Keystore Caller-Gate & Per-Slot ACL Plan (Sprint 1b/2)

> **Implementation Status:** **Planned Sprint 1b/2 patch — NOT applied in `_refs/xous-core` during Sprint 1.** Sprint 1 keeps `_refs/xous-core` unmodified and tracks this gap in [ADR-001](../ADR.md#adr-001--split-signet-comms-and-signet-vault-across-xous-mmu-processes) and [Threat Model](../THREAT_MODEL.md#trust-boundaries).

## 1. Current Upstream Behavior on `board-dabao`

Verified directly against `_refs/xous-core` (`96ea021`):

| Component | Exact Location | Observed Upstream Behavior |
|---|---|---|
| Feature set | [`services/keystore/Cargo.toml#L139-L146`](../../_refs/xous-core/services/keystore/Cargo.toml#L139-L146) | `board-dabao` enables `app-keys` (`keystore-api/app-keys`). |
| Server registration | [`services/keystore/src/main.rs#L20-L25`](../../_refs/xous-core/services/keystore/src/main.rs#L20-L25) | Only `board-baosec` caps clients (`Some(5)`). Under `#[cfg(not(feature = "board-baosec"))]` (including `board-dabao`), `keystore` calls `xns.register_name(SERVER_NAME_KEYS, None)` — **unlimited connections**. |
| IPC dispatch | [`services/keystore/src/platform/baosec/server.rs#L37-L41`](../../_refs/xous-core/services/keystore/src/platform/baosec/server.rs#L37-L41) | `xous::reply_and_receive_next(sid, &mut msg_opt)` yields `msg: &mut MessageEnvelope`, but `msg.sender.pid()` is never checked on any opcode. |
| OWC handlers | [`services/keystore/src/platform/baosec/server.rs#L129-L165`](../../_refs/xous-core/services/keystore/src/platform/baosec/server.rs#L129-L165) | `Opcode::IncOneWayCounter` and `Opcode::GetOneWayCounter` check only public magic constants (`OWC_MAGIC_INC` / `OWC_MAGIC_GET`, explicitly documented as fat-finger guards in [`gen2_api.rs#L56-L59`](../../_refs/xous-core/libs/keystore-api/src/gen2_api.rs#L56-L59)), `offset < MAX_ONEWAY_COUNTERS` (`256`), and `!cfg!(feature = "owc-inc") && offset < APP_OWC_BEGIN` (`128`). |
| App-key handlers | [`services/keystore/src/platform/baosec/server.rs#L166-L200`](../../_refs/xous-core/services/keystore/src/platform/baosec/server.rs#L166-L200), [`store.rs#L465-L512`](../../_refs/xous-core/services/keystore/src/platform/baosec/store.rs#L465-L512) | `Opcode::AppKeyOp` checks only the public constant `APPKEY_GUARD` ([`gen2_api.rs#L60`](../../_refs/xous-core/libs/keystore-api/src/gen2_api.rs#L60)) and that `real_index = index + APPLICATION.get_base()` (`index + 384`) is within `APPLICATION` (`384..1920`, [`offsets/common.rs#L434`](../../_refs/xous-core/libs/bao1x-api/src/offsets/common.rs#L434)). No caller PID or per-slot owner check exists. |

## 2. Attack Surface with Co-Loaded Detached Processes

`signet-comms` has no compile-time `keystore` crate dependency, and Xous MMU page tables isolate `signet-vault`'s RAM from sibling processes. However, because `SERVER_NAME_KEYS` (`"_Keystore server_"`) accepts unlimited connections and performs no caller check, any compromised or co-loaded detached Xous process (for example a future Sprint 2 BLE bridge, a compromised parser, or a debug shell) can open a raw `xous-names` connection to `SERVER_NAME_KEYS` and:

1. **Exfiltrate Signet's signing key:** Call `Opcode::AppKeyOp` with `AppKey::ReadRequest { guard: APPKEY_GUARD, index: 140 }` to read physical RRAM slot `524` (`384 + 140`), recovering the raw 32-byte `secp256k1` private key and forging EIP-3009 authorizations and receipts outside physical approval.
2. **Overwrite or corrupt the signing key:** Call `AppKey::Write { guard: APPKEY_GUARD, index: 140, data }` to permanently clobber RRAM slot `524`.
3. **Exhaust or wear out the spend quota:** Call `Opcode::IncOneWayCounter` on offset `128` (`bao1x_api::APP_OWC_BEGIN`) to permanently burn the 100-tick autonomous `T0` budget or drive slot `128` to its hardware RRAM ceiling (`ONEWAY_MAX_VALUE = 10_000`).
4. **Reach secondary keystore opcodes:** Invoke `AesOracle`, `AesKwp`, `Ephemeral`, `SetFlags`, or `Bootwait` on the same unrestricted server.

## 3. Verified Xous Caller-Identity Primitive

Every Xous IPC `MessageEnvelope` (`Envelope`) exposes a kernel-stamped `sender: MessageSender` field ([`envelope.rs#L6-L9`](../../_refs/xous-core/xous-rs/src/definitions/messages/envelope.rs#L6-L9)):

- `xous::PID` is `core::num::NonZeroU8` ([`definitions.rs#L8`](../../_refs/xous-core/xous-rs/src/definitions.rs#L8)).
- `msg.sender.pid() -> Option<xous::PID>` extracts the 8-bit sender PID from bits `31:24` ([`sender.rs#L13-L16`](../../_refs/xous-core/xous-rs/src/definitions/messages/sender.rs#L13-L16)).
- The Xous kernel constructs `SenderID::new(sidx, sender_idx, Some(pid))` from the calling process context on every IPC delivery ([`kernel/src/syscall.rs#L268`](../../_refs/xous-core/kernel/src/syscall.rs#L268), [`L297`](../../_refs/xous-core/kernel/src/syscall.rs#L297), [`L349`](../../_refs/xous-core/kernel/src/syscall.rs#L349), [`L370`](../../_refs/xous-core/kernel/src/syscall.rs#L370)). Userspace cannot forge `msg.sender.pid()` without a kernel/ASID compromise. Upstream services (`usb-bao1x` at [`main.rs#L336-L348`](../../_refs/xous-core/services/usb-bao1x/src/main.rs#L336-L348), `xous-ticktimer` at [`main.rs#L188`](../../_refs/xous-core/services/xous-ticktimer/src/main.rs#L188)) already rely on `msg.sender.pid()`.

## 4. Proposed Minimal Sprint 1b/2 Patch

1. **Cap `SERVER_NAME_KEYS` connections on Signet builds (`services/keystore/src/main.rs`):**
   Add a dedicated Cargo feature (e.g., `signet-acl`) on `keystore` that registers `xns.register_name(SERVER_NAME_KEYS, Some(1))` instead of `None` — matching `board-baosec`'s `Some(5)` pattern. Once `signet-vault` opens its connection, `CheckedHashMap::connect()` enforces the cap and returns `(None, None)` ([`services/xous-names/src/main.rs#L172-L183`](../../_refs/xous-core/services/xous-names/src/main.rs#L172-L183)): any second process calling non-blocking `xns.request_connection(SERVER_NAME_KEYS)` (`Opcode::Lookup`, [`services/xous-names/src/main.rs#L457-L497`](../../_refs/xous-core/services/xous-names/src/main.rs#L457-L497)) immediately fails with `Err(xous::Error::ServerNotFound)`, while a blocking `Keystore::new(&xns)` / `request_connection_blocking` (`Opcode::BlockingConnect`, [`services/xous-names/src/main.rs#L293-L321`](../../_refs/xous-core/services/xous-names/src/main.rs#L293-L321), [`#L446-L454`](../../_refs/xous-core/services/xous-names/src/main.rs#L446-L454)) is parked indefinitely in `waiting_connections` without ever obtaining a CID.

2. **Bind `signet-vault` owner PID at boot:**
   Note that upstream `xous-names` does not yet implement `AuthenticatedLookup` ([`services/xous-names/src/main.rs#L499-L506`](../../_refs/xous-core/services/xous-names/src/main.rs#L499-L506)). Bind `vault_pid: Option<xous::PID>` using one of two deterministic paths:
   - **Path A (minimal, zero `xous-names` changes):** Pin the deterministic boot-order PID assigned by the Xous loader (`PID 1` kernel; `PID 2..=7` `bao_rram_pkgs` in [`xtask/src/main.rs#L1023-L1025`](../../_refs/xous-core/xtask/src/main.rs#L1023-L1025): `xous-ticktimer`, `keystore`, `xous-log`, `xous-names`, `usb-bao1x`, `bao1x-hal-service`; `PID 8+` detached `apps.uf2` `IniF` images in `xtask` CLI order — `signet-comms` = PID 8, `signet-vault` = PID 9).
   - **Path B (order-independent `xous-names` owner lookup):** Record `owner_pid: Option<xous::PID>` on `xous-names`'s `Connection` during `Opcode::Register` ([`services/xous-names/src/main.rs#L367-L385`](../../_refs/xous-core/services/xous-names/src/main.rs#L367-L385)) and add a restricted owner-PID query so `keystore` resolves the PID that registered `SERVER_NAME_SIGNET_VAULT` once at boot, failing closed while unresolved.

3. **Enforce a per-slot ACL table in `services/keystore/src/platform/baosec/server.rs`:**
   ```rust
   // Conceptual Sprint 1b/2 guard inside keystore's reply_and_receive_next loop:
   let caller_pid: Option<xous::PID> = msg.sender.pid();
   let is_vault = caller_pid.is_some() && caller_pid == vault_pid;
   ```
   - **App key index `140` (physical RRAM slot `524`):** Allow `AppKey::ReadRequest` and `AppKey::Write` **only** when `is_vault`. On any non-owner or `None` PID, skip `store.read_app_key` / `store.write_app_key` and return `AppKey::AccessDenied` ([`rkyv_enum.rs#L47`](../../_refs/xous-core/libs/keystore-api/src/rkyv_enum.rs#L47)), which `keystore::Keystore` already maps to `Err(xous::Error::AccessDenied)` ([`services/keystore/src/lib.rs#L399`](../../_refs/xous-core/services/keystore/src/lib.rs#L399), [`L413`](../../_refs/xous-core/services/keystore/src/lib.rs#L413)).
   - **OWC offset `128` (`bao1x_api::APP_OWC_BEGIN`):** Allow `Opcode::IncOneWayCounter` and `Opcode::GetOneWayCounter` on offset `128` **only** when `is_vault`. For any other caller, refuse without calling `store.owc.inc()` / `store.owc.get()` and return `OneWayErr::OutOfBounds` (or a new `OneWayErr::AccessDenied` variant in Sprint 2 `bao1x-api`).
   - **Fail-closed default:** Reject all non-owner callers on `AppKeyOp`, `IncOneWayCounter`, `GetOneWayCounter`, and secondary privileged opcodes (`AesOracle`, `AesKwp`, `Ephemeral`, `SetFlags`, `Bootwait`) whenever `vault_pid` is unset or `caller_pid != vault_pid`.

## 5. Verification Plan (Sprint 1b/2)

1. **Negative IPC isolation test (co-loaded attacker process):** Build a test `apps.uf2` containing `signet-comms`, `signet-vault`, and a temporary `keystore-acl-probe` process (with `max_conns = Some(2)` temporarily enabled for the ACL test harness so the probe can obtain a CID and reach the server-side PID check).
2. **Assert positive owner path:** Confirm `signet-vault` (owner PID) reads app key index `140` and reads OWC `128` normally.
3. **Assert negative non-owner path:** Confirm `keystore-acl-probe` receives:
   - `Err(xous::Error::AccessDenied)` on `ks.read_app_key(140)` and `ks.write_app_key(140, &[0xAA; 32])`,
   - `Err(OneWayErr::OutOfBounds)` (or `AccessDenied`) on `unsafe { ks.inc_owc(128) }` and `ks.get_owc(128)`,
   - zero change to RRAM slot `524` contents and zero increment to OWC `128`.
4. **Assert connection-cap enforcement:** Restore `max_conns = Some(1)` for the release image and verify a second detached process calling non-blocking `xns.request_connection(SERVER_NAME_KEYS)` immediately receives `Err(xous::Error::ServerNotFound)` once `signet-vault` holds the sole connection (and confirm a blocking `Keystore::new(&xns)` / `request_connection_blocking` call never obtains a CID, remaining parked in `xous-names`'s `waiting_connections`).
