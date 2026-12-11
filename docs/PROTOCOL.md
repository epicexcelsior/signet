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

An eligible payment must match an `AllowedRecipient` entry on all five fields: `chain_id`, `verifying_contract`, `token_name`, `token_version`, and `to` (stored as `recipient`). The generic policy and CLI simulator use epoch 1 with a $1.00 cumulative cap. Mission Control’s simulator uses a $5.00 cap with in-memory state. The detached hardware vault uses epoch 2 and a $5.00 cap; its current slot and rehearsal rules are canonical in [context](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules). Higher tiers can approve spending above these autonomous thresholds. Host classification supplies the tier and displayed summary for `ToolCall`. The shared policy floors an empty tool summary at T1.

| Tier | Policy floor and required input while armed |
|---|---|
| T0 | Auto-approves. An allowlisted payment qualifies when the amount is at most `100_000` micro-USDC and projected cumulative spend stays within the configured cumulative cap. |
| T1 | Tap or hold OK. |
| T2 | An allowlisted payment above the per-call threshold within the cumulative threshold has a T2 floor. Scroll every review line in order, then hold OK. A tap never approves T2. |
| T3 | An unknown recipient/domain or a projected cumulative amount above the threshold has a T3 floor. Scroll every review line in order, dial each of the two uppercase hex characters and confirm it with OK, then press OK again to submit. A mismatch clears the two selections and resets the dial cursor. |

Review begins on the first line. Each rotary input advances at most one line until the end has been seen. At T3, the rotary switches to the hex dial after review. If `confirm_code` is omitted, null, or fails `[0-9A-F]{2}`, the simulator and vault seed the shared fallback with the request nonce. The FSM displays the first byte of `keccak256(nonce)` as two uppercase hex characters. DENY and DENY with Speak-to-Steer can end any pending review. Disarming cancels a pending session or a T0 auto-approval before commit.

The vault replay window holds the latest 256 committed nonces in RAM and loses them on reboot. The on-chain EIP-3009 contract persists used nonces per authorizer and enforces permanent nonce uniqueness for that authorizer within the contract. [ERC-3009 authorization state](https://eips.ethereum.org/EIPS/eip-3009#reference-implementation)

The hardware quota uses `SIGNET_SPEND_OWC_OFFSET = APP_OWC_BEGIN + 1` (OWC slot `129`) and `OWC_QUANTUM_MICRO_USDC = 10_000`; epoch-1 slot `128` remains historical evidence. The vault plans the approval, advances all required hardware ticks, and applies the spend and replay state before signing. After a commit failure it reloads the spend floor from hardware and requires a vault restart before any further approval.

## Transport and physical review

The simulator uses wall-clock expiry and in-memory replay/spend state. USB uses raw 115200 8N1 serial with deadline-enforced NDJSON and a 3,000 ms heartbeat. On Linux, the first Ping after opening Xous CDC (1d50:6197) with a timeout of at least 3,000 ms spends 2,200 ms of that deadline reading and discarding queued bytes before transmission. The host then flushes unread input. Shorter timeouts and later exchanges on the same connection skip the startup drain. The host checks a fresh Pong on the same descriptor before each challenge, skips telemetry within the original deadline, sends short frames together, and paces longer frames. Device replies have priority over new telemetry at line boundaries; a started line must finish. [Implementation and verification](../scripts/patches/README.md)

`signet-comms` requires a recent successful heartbeat before forwarding a challenge. The vault rejects arrival after that deadline and bounds T0 by both heartbeat and request TTL. Interactive T1–T3 review runs within `ttl_ms` while continuously polling STOP. Hardware builds without controls default to disarmed unless explicitly built with `dev-sim-armed`; unsigned `KILL_SWITCH` can never authorize an action.

[Pinout](HARDWARE_PINOUT.md) owns physical inputs; [current evidence](CONTEXT.md) owns silicon status; [threat model](THREAT_MODEL.md) owns caller isolation and signature limits. Optional BLE transports do not change the receipt or authorization contract.
