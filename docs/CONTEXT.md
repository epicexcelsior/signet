# Signet project context

Signet lets a person leave an agent working in an isolated environment, then review or stop consequential actions on a physical device. The demo should show an agent doing useful work, a real protected action, and evidence the audience can verify independently.

## Active Stage Gate

The Sprint 1 silicon gate passed on December 9, 2026. The verified rig is the unified Dabao breadboard running `signet --hw-all` over USB-C. The lab records cover OLED and controls, a Git hook denial, and the two payment outcomes below. Keep the breadboard for Berlin. [Silicon evidence](LAB_LOG.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c), [Wiring and bring-up](HARDWARE_PINOUT.md#monday-bring-up)

1. Lead with Git. Show the agent preparing a change, then use Dabao to decide whether it can update a disposable remote. The browser STOP rehearsal proved that the pending push was blocked and the remote stayed unchanged. Linux sandbox tests prove the approved exact commit can reach a real bare repository. The next integration proof is both outcomes in one model-backed agent workflow with the write credential held by the gateway. [Demo runbook](SANDBOX_GATEWAYS.md#berlin-demo-sequence), [Browser evidence](LAB_LOG.md#2026-12-10--berlin-mission-control-walkthrough)
2. Read the release issue through the host-only GitHub connector, then verify an approved comment and a denied write on a disposable issue. The connector gates and Linux isolation passed local tests. A provider-backed write with Dabao remains pending. [Live gateway setup](SANDBOX_GATEWAYS.md#use-live-host-gateways)
3. Use a confirmed devnet transfer as another protected action after the Git flow works. A live Dabao already approved an offline Solana signature. Use the direct live devnet path to submit and confirm the first transaction, then verify it independently. Keep the x402 fixture for the automatic policy example. [Devnet proof](SANDBOX_GATEWAYS.md#first-confirmed-devnet-transfer)

For the CrossBar submission, retain the receipt and tamper evidence and show the physical interaction. Defer perfboard transfer, Dabao-to-ESP32-C6 UART, Seeker, Solana badge, OpenSK, enclosure, and GPIO fixtures until after Berlin. The standalone C6 result is a USB-powered BLE loopback on a separate board. [BLE evidence](esp32c6_ble_proof.txt), [Perfboard procedure](PERFBOARD_GUIDE.md)

## What the proof covers

- **x402.** Dabao derives the payment digest and review fields from the structured intent. The 5¢ and $45 tests use a local service and a fixture payer. Real Base settlement requires an enrolled payer and token contract execution. [Protocol](PROTOCOL.md), [ERC-3009](https://eips.ethereum.org/EIPS/eip-3009)
- **Solana.** Dabao approves a transaction intent, then the host signs with the isolated Ed25519 key. The browser uses a placeholder blockhash for offline signing. The opt-in CLI and sandbox gateway can fetch a fresh devnet blockhash, submit and poll for confirmation. A funded transfer approved on Dabao remains pending. [Latest USB evidence](LAB_LOG.md#2026-12-10--additional-usb-payment-and-solana-checks)
- **Git and connectors.** The host gateways support GitHub pushes, issue reads and writes, and HTTPS webhook sends. Linux tests verify local Git, credential isolation, and approval gating. A model-backed sandbox session with live writes still needs an end-to-end proof. [Live gateway evidence](LAB_LOG.md#2026-12-10--host-side-live-gateways), [Trust boundaries](THREAT_MODEL.md)
- **Evidence.** `./scripts/check_all.sh` exercises the host, simulator, independent Python signature verifier and Linux integration checks. Record firmware, hardware and chain results separately. Use the existing vault, protocol and demo paths for the next proof. [Evidence ledger](LAB_LOG.md), [Hardening backlog](RESILIENCE_TODO.md)

## Hardware OWC Demo Budget & Rehearsal Rules

The one-way counter (OWC) stores authorized x402 amounts on Dabao. The latest December 10 reading on slot `128` was 4,510 ticks ($45.10 in local fixture authorizations). This leaves zero automatic 5¢ approvals. The next quote will require physical review. Git and Solana tool approvals use zero x402 ticks. Use fresh simulator state to demonstrate automatic 5¢ approval. [Latest bench evidence](LAB_LOG.md#2026-12-10--additional-usb-payment-and-solana-checks), [Policy](PROTOCOL.md#risk-policy-and-review)

The 100-tick ceiling triggers manual review. The RRAM wear ceiling is 10,000 ticks per slot. If a new demo epoch is explicitly needed, change the slot and `policy_epoch` together using an unused application slot (`129..=255`). This allocates a fresh quota. Keep the prior epoch's evidence. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota)

## Project milestones

The working dates are December 15, 2026, 21:00 ET for the CrossBar submission and January 17, 2027 for the next LMU project milestone. Confirm the LMU assessment date against the course schedule. [Sprint 2 and hardening roadmap](ROADMAP.md)

## Run a direction review

In a new Signet session, paste this prompt. Attach or point to the original prompts and relevant session transcripts when they are outside the current workspace.

> Use $signet-project-review to review the current Signet demo and direction against Gabriel’s master prompt. Read my original prompts, inspect the current checkout and latest evidence, and identify the biggest gap between the demo and the real product. Compare the smallest viable options and propose one end-to-end proof with an observable pass and fail.

The [review skill](../.agents/skills/signet-project-review/SKILL.md) holds the procedure. Update this context when the direction changes and record the verification in the [lab log](LAB_LOG.md).
