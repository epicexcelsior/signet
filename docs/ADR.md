# Architecture Decision Records

## ADR-001 — Split signet-comms and signet-vault across Xous MMU processes

Keep USB-CDC NDJSON framing and parsing in `signet-comms`. Put policy, signing, EIP-3009 hashing, quota accounting, and physical I/O in `signet-vault`. The detached applications ship together in `apps.uf2` and exchange requests through a bounded `xous-ipc` page. The integrated `signet --hw-all` image passed the Step 5 USB-C silicon gate on 2026-12-09. [Silicon evidence](LAB_LOG.md)

The MMU separates process memory. The upstream keystore accepts multiple clients. The [Signet system patch](../scripts/patches/README.md) checks the kernel sender PID for app key index 140 (RRAM slot 524) and spend counter 129. This depends on the verified boot layout and matching firmware. The vault’s single IPC connection is still first-come. See the [trust boundaries](THREAT_MODEL.md#trust-boundaries).

## ADR-002 — Share the no_std protocol and policy crate

`signet-proto` is `#![no_std]` and requires `alloc` for its wire types and policy state. The host proxy and detached vault share the v1 envelope types, EIP-712/EIP-3009 hashing, policy, and friction state machine. Golden-vector tests run on the host and verify the shared behavior before hardware integration.

## ADR-003 — Decode quadrature on BIO Core 0

Move Gray-code decoding and contact-bounce filtering off the main Xous CPU. The BIO encoder module samples at a configurable clock quantum derived from the 700 MHz BIO fabric clock and returns signed detent deltas over RX FIFO0 (`+1` CW and `-1` CCW). CW/CCW detents passed live on Dabao `HMV91R` in `bench-all-smoke` on 2026-12-09. [RTL verification](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes), [Silicon evidence](LAB_LOG.md)

## ADR-004 — Hash structured EIP-3009 payment intents at the signer

The signer derives the payment digest from the raw `Eip3009Intent`. It binds the authorization to the token domain, payer, recipient, amount, validity interval, and nonce. The policy checks the allowlist against the domain and recipient. The `signet-oled` SSD1309 SPI2 driver is live-verified on silicon (Step 2) and renders reviewed intent fields in `signet-vault` (`hw-oled` / `--hw-all`). Integrated OLED review and physical T3 denial passed Step 5 on 2026-12-09; the same run produced a 65-byte EIP-3009 signature for the `$0.05` T0 quote and denied the `$45.00` T3 trap. A `ToolCall` inherits host-side shell classification and binds a host-provided action digest. [Wire and policy specification](PROTOCOL.md), [Silicon evidence](LAB_LOG.md)

## ADR-005 — Hardware one-way counters for cumulative x402 spend quota

Persist approved x402 spend in a Baochip-1x application counter and reconstruct the spend floor on reboot. One increment represents `10_000` micro-USDC. An approval that needs hardware increments must commit them before releasing a signature. The threshold limits automatic approvals. A human approval can exceed it. [Counter and replay rules](PROTOCOL.md#risk-policy-and-review)

Rotate the slot and policy epoch together. Epoch 2 uses slot 129 and preserves the epoch 1 history in slot 128. [Current hardware budget](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)

## ADR-006 — Anchor audit verification outside SQLite

Hash-chain SQLite records and verify each signed receipt. The chain detects edits and mid-chain deletions that break links or invalidate signatures. The verifier accepts a pinned signer key through `--expected-pubkey`. To detect truncation or database loss, supply an independently saved head hash with `--expected-head` or row-count floor with `--expected-min-rows`. Keep the checkpoint in a trusted location outside the database. [Audit guarantees](THREAT_MODEL.md#audit-completeness-and-signer-identity)

Step 5 verified all three silicon-signed rows and rejected a 1-byte tampered copy on 2026-12-09. See the current scope for subsequent physical checks. Developer-mode key and side-channel limits still apply. [Silicon evidence](LAB_LOG.md), [Perfboard guide](PERFBOARD_GUIDE.md), [Scope](CONTEXT.md#active-stage-gate), [Physical and firmware limits](THREAT_MODEL.md#physical-and-firmware-limits)
