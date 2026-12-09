# Signet Threat Model

## Security objective

Require risk-proportional approval before a Claude Code hook permits a tool call or Signet releases an x402 payment authorization. The Sprint 1 silicon gate passed on 2026-12-09 on Dabao `HMV91R`: `bench-all-smoke` verified Steps 3+4 controls, and `signet --hw-all` over USB-C verified T3 tool denial, a `$0.05` T0 payment authorization with hardware OWC accounting, a `$45.00` T3 payment denial, and signed audit verification with tamper rejection. This establishes the observed hardware flow; upstream keystore access policy still needs the caller isolation described below. [Silicon evidence](LAB_LOG.md)

## Trust boundaries

| Boundary | Security property and scope |
|---|---|
| Host → `signet-comms` | Treat USB NDJSON as untrusted. The detached parser accepts host `ping` and `challenge` frames and forwards bounded payloads to the vault. |
| `signet-comms` → `signet-vault` | Separate Xous MMU address spaces protect the vault's process memory. The vault registers one named IPC connection and uses a bounded `rkyv` page exchange. A connection limit alone does not authenticate the caller's PID. |
| Dabao applications → upstream `keystore` | The permissive Dabao branch registers with `register_name(SERVER_NAME_KEYS, None)`, which permits unlimited connections. The app-key handler checks the operation guard and app slot range and lacks per-PID/per-slot access-control lists (ACLs). `signet-comms` has no direct keystore dependency, but an equivalent Xous client can reach the same service. Full process isolation of Signet's stored key and quota requires a custom keystore caller gate and connection-limit patch in Sprint 1b/2. [Service registration](../_refs/xous-core/services/keystore/src/main.rs#L23-L25), [App-key IPC handler](../_refs/xous-core/services/keystore/src/platform/baosec/server.rs#L166) |

## Threats and controls

| Threat | Control and residual risk |
|---|---|
| Prompt injection or rogue agent invokes a dangerous shell command | The Claude `PreToolUse` hook classifies shell commands on the host. A T3 classification invokes sequential review and the code-dial gate. For `ToolCall`, the device relies on the host's tier, summary, and `action_hash`. A compromised host can misrepresent the command or bypass the hook. |
| Hostile x402 server claims T0 for a transfer to an untrusted destination | The shared policy uses a domain-bound recipient allowlist and amount thresholds. The signer hashes the raw EIP-3009 fields itself, binding the authorization to the actual recipient, amount, token domain, and nonce. The SSD1309 SPI2 display passed Step 2; integrated OLED review and physical denial passed Step 5 on 2026-12-09 (`/api/trap` `$45.00` T3 DENY). [Protocol](PROTOCOL.md), [Silicon evidence](LAB_LOG.md) |
| Repeated x402 micro-payments drain the autonomous quota | The default $1.00 cumulative threshold escalates further spending to T3 for manual approval. The simulator tracks spend in memory. The detached vault uses the Baochip one-way counter to preserve the spend floor across reboots. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota) |
| Link loss or disarming during review | The host `UsbSerialTransport` (`termios` 115200 8N1 + `poll(2)` deadlines + 3,000 ms `Ping`/`Pong` heartbeat) fails closed on hangup, timeout, malformed, or oversized frames and is verified across 9 Linux PTY loopback tests. The detached code uses a 3,000 ms heartbeat deadline and returns an unsigned `KILL_SWITCH` while disarmed. Physical USB-CDC approval passed Step 5, and fail-closed `PC8` switch transitions passed `bench-all-smoke` on 2026-12-09. Physical mid-prompt `PC8` override on `signet --hw-all` remains **`PENDING ON SILICON`**. |
| Audit database tampering | `verify-log` checks SHA-256 chain links and each signed receipt. It detects a mid-chain edit or deletion that changes a stored row hash, breaks a link, or invalidates a receipt signature. Use `--expected-pubkey` to verify receipt signer identity against a trusted pin. |

### Audit completeness and signer identity

A valid prefix can survive removal of the final rows, and a wiped database can appear as an empty chain. Detect these cases by retaining a trusted checkpoint outside the database. Use `--expected-head` when the exact head hash is known or `--expected-min-rows` to reject a chain shorter than a trusted minimum. The row-count check establishes only a lower bound. The signer pin verifies identity and does not establish log completeness. The hash chain is unkeyed. An attacker with write access can rebuild links around retained signed rows or recompute hashes for host-only fields, so verifying signatures and anchoring a trusted head are both important.

## Physical and firmware limits

- **Pending physical checks.** Perfboard transfer and post-solder `ping` remain **`PENDING ON SILICON`**, as does the integrated mid-prompt `PC8` override. [Perfboard guide](PERFBOARD_GUIDE.md). Sprint 2 scope (`ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`) remains parked. [Current scope](CONTEXT.md#active-stage-gate)
- **Developer-mode key extraction.** Booting a developer-signed image erases Baochip secrets and advances the `DEVELOPER_MODE` counter subject to its wear limit. Signet's current app-slot key lacks `collateral`-backed wrapping. The post-hackathon plan is a third-party countersigned `boot1`, private `collateral`-backed key derivation, and `lockdown`. The `collateral` range is `261..=264`. The private range is `261..264` (slots 261–263), and slot `264` is public introspection. [Secure boot design](../_refs/xous-core/README-baochip.md), [Slot definitions](../_refs/xous-core/libs/bao1x-api/src/offsets/common.rs#L381-L389)
- **Fault injection and side channels.** Signet defers Baochip voltage-glitch hardening and hardware PKE clock skipping. Current `k256` signing runs in software. [Hardening roadmap](ROADMAP.md#silicon-hardening)
