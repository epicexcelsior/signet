# Signet Session Digest — Dec 6, 2026

## Six-agent audit and Wave 1/Wave 2 fixes

The six-agent Codex (`gpt-6.2-sol`) audit drove tonight's protocol, simulator, audit, and firmware hardening. The fixes cover domain-bound payment allowlisting, recoverable EIP-3009 signatures, signed receipt field binding, signer pins and audit checkpoints, bounded relative TTL, sequential T3 review with deterministic fallback codes, unsigned hardware disarm rejection, and one-way counter commit ordering. The remaining platform boundary issue is the upstream Dabao keystore, whose unrestricted connections and lack of per-caller slot enforcement require a Sprint 1b/2 gate. [Protocol](PROTOCOL.md), [Threat model](THREAT_MODEL.md)

## Verification

| Layer | Result |
|---|---|
| Shared protocol and policy | `cargo test -p signet-proto --locked` passed 12 tests. `cargo check -p signet-proto --locked --no-default-features --features alloc` passed. |
| Host simulator | `cargo test --workspace --locked` passed 26 tests across the host and protocol crates. Workspace Clippy passed. `MockTuiTransport` supports T0–T3 and typed Speak-to-Steer. The host USB transport remains a fail-closed stub. [Full check results](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes) |
| BIO RTL | Verilator loaded 69 words from the 274-byte binary. With a 700 MHz fabric clock and 10 MHz sampling quantum, the 34,000-cycle adversarial two-bit jump test drained exactly `[+1, +1, -1]`. The saved proof uses `debounce_samples = 4`. Rerunning with `debounce_samples = 1` produced the same result. [BIO evidence](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes) |
| Reference Xous image | `dabao-console` built to `loader.uf2`, `xous.uf2`, and `apps.uf2`. The detached Signet applications are a separate build for subsequent integration and have yet to run on the board. |

## Approval flow

The host builds a v1 challenge from a Claude `PreToolUse` request or an x402 payment intent. The simulator applies the shared policy today. The hardware design routes NDJSON through the detached `signet-comms` parser and bounded IPC to `signet-vault`. The signer derives the payment digest from raw EIP-3009 fields and checks the full token domain and destination. For a tool call, the policy relies on host-side shell classification and the host action digest.

The vault is intended to collect physical input, commit quota using OWC offset `128`, and sign with the key at app index `140` (physical data slot `524`). Xous isolates the process memory. The upstream keystore limitation still applies to the persisted key and quota. The proxy verifies approval receipts and appends the audit record. Log completeness requires an external trusted checkpoint. [Architecture decisions](ADR.md)

## Monday, Dec 7 bring-up

1. Confirm Screen #1 and its bus from the backplate. Flash the reference `dabao-console` image and verify its console. Test the display alone with `i2cdetect probe` only if it is I2C. If it is SPI, run the SPI display smoke test.
2. Disconnect the display and test the ALPS encoder alone, checking Core 0 RX FIFO0 for signed detent deltas.
3. Integrate after both tests pass. Introduce other peripherals one at a time. Flash the detached Signet build separately when the display, controls, and USB approval path are ready. [Pinout and flashing sequence](HARDWARE_PINOUT.md#monday-bring-up)
