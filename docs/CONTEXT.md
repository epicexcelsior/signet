# Signet project context

Signet is a physical approval firewall for sandboxed AI agents. An agent works in a Linux bubblewrap sandbox and asks the trusted host gateway to perform protected actions. Dabao lets the operator review and stop those actions. The gateway verifies and records signed decisions.

## Active Stage Gate

The Sprint 1 silicon gate passed on December 9, 2026. Keep the unified Dabao breadboard running `signet --hw-all` over USB-C for the demo. [Wiring and bring-up](HARDWARE_PINOUT.md#monday-bring-up)

- **COMPILED / SIMULATED**. The host build and local tests cover live GitHub push (`git-gate --live`), GitHub issue reads and writes (`gh-issue-gate`), comms webhook delivery (`webhook-gate`), and Devnet RPC submission and confirmation (`solana-gate --live-devnet`). The host also read a public GitHub issue and reached a deliberate simulator denial after live Devnet genesis and blockhash queries. [Host gateway evidence](LAB_LOG.md#2026-12-10--host-side-live-gateways)
- **LIVE ON SILICON**. Dabao verified signed x402 fixture decisions and hardware spend accounting, blocked a pending scratch Git push with physical STOP, and approved an intent that the host signed offline with its Solana key. The bench verified the receipt chain and rejected a tampered copy. [December 9 proof](LAB_LOG.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c), [December 10 browser proof](LAB_LOG.md#2026-12-10--berlin-mission-control-walkthrough), [Offline Solana signature](LAB_LOG.md#2026-12-10--additional-usb-payment-and-solana-checks)
- **LIVE ON SILICON**. The Linux `bwrap` CLI gateway read GitHub Issue #1 without a prompt, blocked three writes on physical DENY, and delivered four actions after physical T2 approval. The approved GitHub push reached the reviewed commit, Issue #1 received a comment, `ntfy.sh` accepted the webhook, and a 0.001 SOL Devnet transfer finalized. The pinned audit verified seven signed receipts and the x402 counter stayed at 4,510 ticks. [December 10 external integrations proof](LAB_LOG.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet)
- **PENDING ON SILICON**. Run the browser-driven Mission Control walkthrough in live mode with physical approvals and verify the external effects. Perfboard transfer and Dabao-to-ESP32-C6 UART on `PC11`/`PB3` remain deferred until after Berlin. [Mission Control walkthrough](SANDBOX_GATEWAYS.md#mission-control-dashboard), [Perfboard procedure](PERFBOARD_GUIDE.md)

Keep `~/.config/signet-live.env` and the Devnet keypair on the host with mode `0600`. Neither file is mounted into `bwrap`. The agent passes intents over the Unix socket. [Live variables and credential boundary](SANDBOX_GATEWAYS.md#use-live-host-gateways), [Threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

For the CrossBar submission, retain the receipt and tamper evidence and show the physical interaction. Defer perfboard transfer, Dabao-to-ESP32-C6 UART, Seeker, Solana badge, OpenSK, enclosure, and GPIO fixtures until after Berlin. The separate ESP32-C6 board completed its standalone USB-powered BLE loopback. [BLE evidence](evidence/esp32c6_ble_proof.txt), [Perfboard procedure](PERFBOARD_GUIDE.md), [Hardening backlog](deferred/RESILIENCE_TODO.md)

## Hardware OWC Demo Budget & Rehearsal Rules

The one-way counter (OWC) stores authorized x402 amounts on Dabao. The latest December 10 reading on slot `128` was 4,510 ticks ($45.10 in local fixture authorizations). This leaves zero automatic 5¢ approvals. The next quote will require physical review. The live external integrations used zero x402 ticks. Use fresh simulator state to demonstrate automatic 5¢ approval. [Latest bench evidence](LAB_LOG.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet), [Policy](PROTOCOL.md#risk-policy-and-review)

The 100-tick ceiling triggers manual review. The RRAM wear ceiling is 10,000 ticks per slot. If a new demo epoch is explicitly needed, change the slot and `policy_epoch` together using an unused application slot (`129..=255`). This allocates a fresh quota. Keep the prior epoch's evidence. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota)

## Project milestones

The working dates are December 15, 2026, 21:00 ET for the CrossBar submission and January 17, 2027 for the next LMU project milestone. Confirm the LMU assessment date against the course schedule. [Sprint 2 and hardening roadmap](deferred/ROADMAP.md)

## Run a direction review

In a new Signet session, paste this prompt. Attach or point to the original prompts and relevant session transcripts when they are outside the current workspace.

> Use $signet-project-review to review the current Signet demo and direction against Gabriel’s master prompt. Read my original prompts, inspect the current checkout and latest evidence, and identify the biggest gap between the demo and the real product. Compare the smallest viable options and propose one end-to-end proof with an observable pass and fail.

The [review skill](../.agents/skills/signet-project-review/SKILL.md) holds the procedure. Update this context when the direction changes and record the verification in the [lab log](LAB_LOG.md).
