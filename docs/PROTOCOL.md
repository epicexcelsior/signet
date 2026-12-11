# Signet Protocol Specification (v1)

## NDJSON framing

`WireFrame` encodes one UTF-8 JSON object per line, terminated by LF (`\n`). The top-level `frame` tag selects the payload, whose fields appear beside the tag. Every v1 frame carries `v: 1` (`u8`). The host sends `ping` and `challenge`, and the device returns `pong` and `receipt`.

The host NDJSON codec limits a complete line, including its terminator, to `MAX_FRAME_BYTES = 4096`. The detached Dabao comms application receives newline-delimited chunks through `UsbHid::serial_wait_ascii(Some('\n'))` and limits the JSON payload before LF to 4,096 bytes. It forwards the original JSON bytes to the vault with `MAX_IPC_PAYLOAD = 4096`. Fixed-size byte arrays are JSON hex strings of exactly 20 or 32 decoded bytes, as specified per field. Serializers emit lowercase hex with a `0x` prefix. Decoders also accept uppercase hex, `0X`, or no prefix.

```json
{"frame":"ping","v":1,"ts_ms":1796600000000}
{"frame":"pong","v":1,"armed":true,"cumulative_spent_micro_usdc":50000,"device_ts_ms":2750}
```

`ts_ms` is the host timestamp in milliseconds. `armed` is a boolean, `cumulative_spent_micro_usdc` is a `u64` in USDC base units, and `device_ts_ms` is a `u64` in the responding transport's clock domain. The simulator uses Unix milliseconds. The vault uses its local tick timer. Consumers must avoid comparing those clocks for expiry.

### OLED and control telemetry

Dabao may interleave optional `ui_tick` frames with its replies. A tick carries the armed state, animation frame, review progress, and optional button levels, dial movement, net detents since boot, and spend total. When `oled_frame` is present, it holds 1,024 SSD1309 framebuffer bytes encoded as 2,048 lowercase hex digits. Pixel `(x, y)` is bit `y % 8` of byte `(y / 8) * 128 + x`, where division is integral. Mission Control paints these bits directly. The simulator generates the same bytes with the shared Rust renderer. If the stream pauses after a valid frame, the browser retains the image and labels it as paused. A fresh dashboard displays a blank mirror until it receives its first frame.

Telemetry is best-effort. The device may drop an unsent frame to prioritize approval traffic. Only a verified receipt can authorize a protected action.

## Challenge

```json
{"frame":"challenge","v":1,"challenge_id":"demo-1","nonce":"0x0101010101010101010101010101010101010101010101010101010101010101","ts_ms":1796600000000,"expires_ms":1796600060000,"ttl_ms":60000,"kind":"tool_call","host_claimed_tier":"T2","summary_lines":["git push origin main","repo: signet"],"action_hash":"0x0202020202020202020202020202020202020202020202020202020202020202","confirm_code":null,"eip3009":null}
```

| Field | Type and semantics |
|---|---|
| `challenge_id` | String echoed by the receipt. |
| `nonce` | 32-byte replay nonce. For a payment, it must equal `eip3009.nonce`. |
| `ts_ms`, `expires_ms` | Host Unix milliseconds as `u64`. The wall-clock policy path rejects when `now_ms > expires_ms`. |
| `ttl_ms` | Relative lifetime as `u64`. The policy rejects values above `300_000` ms. The local monotonic path rejects when elapsed time since receipt exceeds `ttl_ms`. Omission decodes to zero for legacy wall-clock callers. |
| `kind` | `tool_call` or `x402_payment`. |
| `host_claimed_tier` | `T0`, `T1`, `T2`, or `T3`. The policy takes the maximum of this tier and its computed floor. |
| `summary_lines` | Array of strings for review. Payment displays can add lines built from the structured intent. |
| `action_hash` | 32-byte host action digest. Payment authorization derives its digest from the structured intent. |
| `confirm_code` | Optional string. Missing, null, and invalid codes use the T3 fallback described below. |
| `eip3009` | Optional `Eip3009Intent` object. Required for `x402_payment`. |

### EIP-3009 intent

| Field | Type and semantics |
|---|---|
| `chain_id` | `u64` EVM chain ID. |
| `token_name`, `token_version` | EIP-712 domain strings. |
| `verifying_contract` | 20-byte contract address in the EIP-712 domain. |
| `from`, `to` | 20-byte payer and recipient addresses. |
| `value_micro_usdc` | `u64` amount in six-decimal USDC base units. `100_000` is $0.10. |
| `valid_after`, `valid_before` | `u64` Unix seconds for the contract's exclusive lower and upper validity bounds. |
| `nonce` | 32-byte authorization nonce. |

The signer computes the digest from the raw intent. The EIP-712 domain hashes `token_name` and `token_version` as UTF-8 and ABI-encodes those hashes with the domain type hash, `chain_id`, and `verifying_contract`. The authorization struct ABI-encodes the `TransferWithAuthorization` type hash, `from`, `to`, `value_micro_usdc`, `valid_after`, `valid_before`, and `nonce` in that order. The final digest is `keccak256(0x1901 || domain_separator || struct_hash)`. [Shared digest implementation](../crates/signet-proto/src/eip3009.rs)

## Receipt

```json
{"frame":"receipt","v":1,"challenge_id":"demo-1","effective_tier":"T2","decision":"KILL_SWITCH","request_voice_steer":false,"voice_steer_note":null,"signed_digest":"0x0202020202020202020202020202020202020202020202020202020202020202","signature":"0x","signer_pubkey":"0x0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798","policy_epoch":1,"cumulative_spent_micro_usdc":50000,"device_ts_ms":2800}
```

| Field | Type and semantics |
|---|---|
| `frame`, `v`, `challenge_id` | `receipt`, `1`, and the request's string ID. |
| `effective_tier` | `T0`, `T1`, `T2`, or `T3`. |
| `decision` | `ALLOW`, `DENY`, `KILL_SWITCH`, or `TIMEOUT`. |
| `request_voice_steer` | Boolean set by the Speak-to-Steer denial action. |
| `voice_steer_note` | Optional redirect string, serialized as null when absent. |
| `signed_digest` | 32-byte tool `action_hash` or the computed EIP-3009 digest for a payment intent. |
| `eip3009_signature` | Required for a payment approval and omitted when absent. Exactly 65 bytes in hex, `r \|\| s \|\| v`, with EVM recovery byte `27` or `28`. It authenticates the EIP-3009 digest. |
| `signature` | Hex of the 64-byte compact low-S secp256k1 ECDSA signature (`r \|\| s`) over `canonical_receipt_digest`. An unsigned rejection has an empty signature. |
| `signer_pubkey` | Hex SEC1 public key. The vault emits the 33-byte compressed encoding, including in its unsigned `KILL_SWITCH` response. |
| `policy_epoch`, `cumulative_spent_micro_usdc`, `device_ts_ms` | `u32` policy epoch, `u64` cumulative amount in USDC base units, and `u64` device timestamp in milliseconds. |

The canonical receipt digest uses Keccak-256 with the domain prefix `SIGNET_RECEIPT_V1`. It binds the version, challenge ID, tier, decision, voice-steer flag and note, `signed_digest`, optional payment signature, policy epoch, cumulative spend, and device timestamp. The host verifies the receipt signature, checks the signer pin when configured, and matches the receipt challenge ID and action digest. A payment approval also requires a recoverable authorization signature that matches the receipt signer. An unsigned hardware rejection can never authorize an action. [Canonical field encoding](../crates/signet-proto/src/types.rs)

## Risk policy and review

An eligible payment must match an `AllowedRecipient` entry on all five fields: `chain_id`, `verifying_contract`, `token_name`, `token_version`, and `to` (stored as `recipient`). The risk thresholds are defaults for automatic approval, and higher tiers can approve spending above them. Host classification supplies the tier and displayed summary for `ToolCall`. The shared policy floors an empty tool summary at T1.

| Tier | Policy floor and required input while armed |
|---|---|
| T0 | Auto-approves. An allowlisted payment qualifies when the amount is at most `100_000` micro-USDC and projected cumulative spend is at most `1_000_000` micro-USDC. |
| T1 | Tap or hold OK. |
| T2 | An allowlisted payment above the per-call threshold within the cumulative threshold has a T2 floor. Scroll every review line in order, then hold OK. A tap never approves T2. |
| T3 | An unknown recipient/domain or a projected cumulative amount above the threshold has a T3 floor. Scroll every review line in order, dial each of the two uppercase hex characters and confirm it with OK, then press OK again to submit. A mismatch clears the two selections and resets the dial cursor. |

Review begins on the first line. Each rotary input advances at most one line until the end has been seen. At T3, the rotary switches to the hex dial after review. If `confirm_code` is omitted, null, or fails `[0-9A-F]{2}`, the simulator and vault seed the shared fallback with the request nonce. The FSM displays the first byte of `keccak256(nonce)` as two uppercase hex characters. DENY and DENY with Speak-to-Steer can end any pending review. Disarming cancels a pending session or a T0 auto-approval before commit.

The vault replay window holds the latest 256 committed nonces in RAM and loses them on reboot. The on-chain EIP-3009 contract persists used nonces per authorizer and enforces permanent nonce uniqueness for that authorizer within the contract. [ERC-3009 authorization state](https://eips.ethereum.org/EIPS/eip-3009#reference-implementation)

The hardware quota uses `APP_OWC_BEGIN` (OWC offset `128`) and `OWC_QUANTUM_MICRO_USDC = 10_000`. The vault plans the approval, advances all required hardware ticks, and applies the spend and replay state before signing. After a commit failure it reloads the spend floor from hardware and requires a vault restart before any further approval.

## Simulator and hardware bring-up

- **Host simulator.** `MockTuiTransport` implements interactive and scripted review with in-memory state and signed receipts, including simulator `KILL_SWITCH`. It uses wall-clock `expires_ms` and rechecks expiry at approval. Speak-to-Steer captures a typed redirect note, which the Claude hook can include in `permissionDecisionReason`.
- **Host USB link.** `UsbSerialTransport` implements raw Unix/Linux `termios` (115200 8N1) + `poll(2)` deadline-enforced NDJSON exchange over USB-CDC (e.g. `/dev/ttyACM0`), flushing stale RX bytes before each request and verifying a live `Ping`/`Pong` heartbeat (`HEARTBEAT_TIMEOUT_MS = 3000`) on the same descriptor before sending a `Challenge`. Verified across 9 Linux PTY loopback integration tests (CLI `ping`, `hook-claude --usb`, `demo-x402 --usb`, hangup/timeout/oversized/malformed fail-closed cases). Physical Dabao USB-CDC integration **PASSED LIVE ON SILICON** in Step 5 on 2026-12-09. The host sends frames up to 64 bytes in one write when possible so short heartbeats stay together. It paces larger frames in 32-byte chunks with a 5 ms gap to mitigate the upstream USB RX overwrite race. [Resilience backlog](deferred/RESILIENCE_TODO.md)
- **Detached Dabao link.** `signet-comms` requires a recent successful `Ping`/`Pong` within 3,000 ms (`HEARTBEAT_TIMEOUT_MS`) before forwarding a challenge to `signet-vault`. `signet-vault` rejects stale arrivals (`recv_ms > heartbeat_deadline_ms`), bounds autonomous `T0` signing by both the heartbeat window and `req.ttl_ms`, and allows interactive `T1`–`T3` physical review up to `req.ttl_ms` while continuously polling the stop-switch.
- **Physical controls.** The detached vault defaults to disarmed when built without `hw-controls` or `dev-sim-armed` (returning unsigned `KILL_SWITCH`, `signature: "0x"`, no `eip3009_signature`). Enabling `hw-oled` activates the live-verified SSD1309 SPI2 display driver (`dabao-app/signet-oled`); enabling `hw-controls` (which implies `hw-oled`) binds the `PC8` fail-closed stop-switch, `PC7`/`PB1` buttons, `PB2` piezo, and BIO Core 0 `quad_encoder`. Steps 3+4 **PASSED LIVE ON SILICON** with unified `bench-all-smoke` on 2026-12-09 (OK tap/hold, DENY, piezo chimes, CW/CCW detents, `KILL_SWITCH`/`ARMED` transitions). Step 5 `signet --hw-all` + `./scripts/berlin_demo.sh --usb /dev/ttyACM0` also passed: tool T3 DENY, `$0.05` T0 ALLOW with a 65-byte EIP-3009 signature and OWC slot `128` `0 → 5` ticks, `$45.00` T3 DENY, all 3 signed receipts verified, and 1-byte tamper rejected. [Silicon evidence](LAB_LOG.md), [Hardware bring-up](HARDWARE_PINOUT.md#monday-bring-up)

**`PENDING ON SILICON`:** Perfboard transfer with post-solder USB checks. The integrated physical mid-prompt `PC8` test passed on 2026-12-10. [Bench evidence](LAB_LOG.md#2026-12-10--berlin-bench-physical-stop-during-git-review) [Perfboard guide](PERFBOARD_GUIDE.md). The gate pass does not resolve upstream keystore per-PID/per-slot ACLs or developer-mode and side-channel limits. [Threat model](THREAT_MODEL.md). Sprint 2 scope (`ESP32-C6 BLE/Wi-Fi`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`) remains parked. [Active stage gate](CONTEXT.md#active-stage-gate)
