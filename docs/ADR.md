# Architecture Decision Records

## ADR-001 — Split signet-comms and signet-vault across Xous MMU processes

Keep USB-CDC NDJSON framing and parsing in `signet-comms`. Put policy, signing, EIP-3009 hashing, quota accounting, and physical I/O in `signet-vault`. The detached applications are intended to ship together in `apps.uf2` and exchange requests through a bounded `xous-ipc` page.

The MMU protects each process's memory, and the parser has no direct keystore dependency. Upstream Dabao `keystore` accepts unlimited connections and provides app-key operations without per-PID/per-slot ACLs. The vault's separate one-connection limit does not authenticate its caller. Full process isolation of the persisted key and spend quota depends on a custom keystore caller gate and connection-limit patch in Sprint 1b/2. [Upstream registration](../_refs/xous-core/services/keystore/src/main.rs#L23-L25), [Threat model](THREAT_MODEL.md#trust-boundaries)

The vault's signing key uses app key index `140`. Upstream adds the `APPLICATION` base `384`, so the physical RRAM data slot is `524`. Spend uses the separate OWC offset `128`. The planned collateral-backed secure boot uses slots `261..=264`. Private slots are `261..264` (261–263), with public introspection at slot `264`. [Application slot mapping](../_refs/xous-core/services/keystore/src/platform/baosec/store.rs#L466-L492), [Slot definitions](../_refs/xous-core/libs/bao1x-api/src/offsets/common.rs#L381-L389)

## ADR-002 — Share the no_std protocol and policy crate

`signet-proto` is `#![no_std]` and requires `alloc` for its wire types and policy state. The host proxy and detached vault share the v1 envelope types, EIP-712/EIP-3009 hashing, policy, and friction state machine. Golden-vector tests run on the host and verify the shared behavior before hardware integration.

## ADR-003 — Decode quadrature on BIO Core 0

Move Gray-code decoding and contact-bounce filtering off the main Xous CPU. The BIO encoder module samples at a configurable clock quantum derived from the 700 MHz BIO fabric clock and returns signed detent deltas over RX FIFO0 (`+1` CW and `-1` CCW). [RTL verification](LAB_LOG.md#2026-12-06--six-agent-audit-and-wave-1wave-2-fixes)

## ADR-004 — Hash structured EIP-3009 payment intents at the signer

The signer derives the payment digest from the raw `Eip3009Intent`. It binds the authorization to the token domain, payer, recipient, amount, validity interval, and nonce. The policy checks the allowlist against the domain and recipient. The `signet-oled` SSD1309 SPI2 driver is live-verified on silicon (Step 2) and wired into `signet-vault` (`hw-oled` / `--hw-all`) to render reviewed intent fields, while live Step 5 challenge-display verification on silicon remains pending. A `ToolCall` inherits host-side shell classification and binds a host-provided action digest. [Wire and policy specification](PROTOCOL.md)

## ADR-005 — Hardware one-way counters for cumulative x402 spend quota

Persist approved x402 spend with Baochip-1x `APP_OWC_BEGIN` (offset `128`) and reconstruct the spend floor on reboot. One increment represents `10_000` micro-USDC. An approval that needs hardware increments must commit them before releasing a signature. The threshold limits automatic approvals. A human approval can exceed it. [Counter and replay rules](PROTOCOL.md#risk-policy-and-review)

## ADR-006 — Anchor audit verification outside SQLite

Hash-chain SQLite records and verify each signed receipt. The chain detects edits and mid-chain deletions that break links or invalidate signatures. The verifier accepts a pinned signer key through `--expected-pubkey`. To detect truncation or database loss, supply an independently saved head hash with `--expected-head` or row-count floor with `--expected-min-rows`. Keep the checkpoint in a trusted location outside the database. [Audit guarantees](THREAT_MODEL.md#audit-completeness-and-signer-identity)
