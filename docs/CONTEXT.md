# Signet project context

Signet is a physical approval firewall for sandboxed AI agents. An agent works in a Linux bubblewrap sandbox and asks the trusted host gateway to perform protected actions. Dabao lets the operator review and stop those actions. The gateway verifies and records signed decisions.

## Active Stage Gate

Berlin is closed. The feature branch records the verified Kev, Dabao and GitHub demo. The next bench checks are follow-up work. [Berlin closeout evidence](LAB_LOG.md#2026-12-11--berlin-closeout)

The Sprint 1 silicon gate passed on December 9, 2026. Keep the unified Dabao breadboard running `signet --hw-all` over USB-C for the demo. [Wiring and bring-up](HARDWARE_PINOUT.md#monday-bring-up)

- **COMPILED / SIMULATED**. The host build and local tests cover live GitHub push (`git-gate --live`), GitHub issue reads and writes (`gh-issue-gate`), comms webhook delivery (`webhook-gate`), and Devnet RPC submission and confirmation (`solana-gate --live-devnet`). The host also read a public GitHub issue and reached a deliberate simulator denial after live Devnet genesis and blockhash queries. [Host gateway evidence](LAB_LOG.md#2026-12-10--host-side-live-gateways)
- **LIVE ON SILICON**. Dabao verified signed x402 fixture decisions and hardware spend accounting, blocked a pending scratch Git push with physical STOP, and approved an intent that the host signed offline with its Solana key. The bench verified the receipt chain and rejected a tampered copy. [December 9 proof](LAB_LOG.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c), [December 10 browser proof](LAB_LOG.md#2026-12-10--berlin-mission-control-walkthrough), [Offline Solana signature](LAB_LOG.md#2026-12-10--additional-usb-payment-and-solana-checks)
- **LIVE ON SILICON**. The Linux `bwrap` CLI gateway read GitHub Issue #1 without a prompt, blocked three writes on physical DENY, and delivered four actions after physical T2 approval. The approved GitHub push reached the reviewed commit, Issue #1 received a comment, `ntfy.sh` accepted the webhook, and a 0.001 SOL Devnet transfer finalized. The pinned audit verified seven signed receipts and the x402 counter stayed at 4,510 ticks. [December 10 external integrations proof](LAB_LOG.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet)
- **COMPILED / SIMULATED**. On `feat/bit-playdate-opencode`, Mission Control shows **Agent → Dabao → Result**. The browser paints OLED framebuffers from Dabao over USB and uses the same scene renderer in simulation. The dashboard ran installed OpenCode inside `bwrap`, read public Issue #1, committed the demo file locally, and received a verified simulator denial for the protected Git push. [December 11 simplification proof](LAB_LOG.md#2026-12-11--mission-control-simplification-and-framebuffer-mirror)
- **LIVE ON SILICON**. The full Xous USB IRQ update and rebuilt host verified the heartbeat, a complete OLED-to-browser frame, and a physical approval that released exactly the reviewed scratch Git commit. The pinned audit verified one signed receipt. [USB bench proof](LAB_LOG.md#2026-12-11--dabao-usb-heartbeat-timeout-after-framebuffer-flash)
- **COMPILED / SIMULATED**. The polished OLED has a detent-driven progress bar, the Bit latch character, and two-second result screens. Mission Control shows the active OpenCode sandbox call, whether Kev was consulted, the assessment source and reason, and the signed decision. Open **Live terminal** for process output. [Activity trace proof](LAB_LOG.md#2026-12-11--opencode-and-kev-activity-trace) [Design and inspector proof](LAB_LOG.md#2026-12-11--oled-review-and-live-inspector)
- **LIVE ON SILICON**. The revised Bit artwork matched the physical OLED framebuffer and the browser over USB after the app flash. A host change sends short heartbeats in one serial write. Eight of nine fresh `doctor` calls passed and the USB dashboard started. [USB startup evidence](LAB_LOG.md#2026-12-11--oled-review-and-live-inspector)
- **LIVE ON SILICON / EXTERNALLY VERIFIED**. Local Kev-0.8B returned `allow` on a Git push in USB Mission Control. Signet kept the T2 floor, verified Dabao's signed approval, and released the reviewed commit. An independent GitHub API read matched the commit. [Kev bench evidence](LAB_LOG.md#2026-12-11--local-kev-with-usb-mission-control) · [Demo walkthrough](SANDBOX_GATEWAYS.md#demo-kev-with-dabao)
- **PENDING ON SILICON** after Berlin. Recheck the revised OLED mirror through dial, denial, and STOP transitions. Run the OpenCode-initiated path through physical approval and independent GitHub verification in one session. The branch’s OWC uses slot `129` and a `$5.00` ceiling. [USB diagnosis](LAB_LOG.md#2026-12-11--dabao-usb-heartbeat-timeout-after-framebuffer-flash) · [Mission Control walkthrough](SANDBOX_GATEWAYS.md#mission-control-dashboard)

Keep `~/.config/signet-live.env` and the Devnet keypair on the host with mode `0600`. Neither file is mounted into `bwrap`. The agent passes intents over the Unix socket. [Live variables and credential boundary](SANDBOX_GATEWAYS.md#use-live-host-gateways), [Threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

For the CrossBar submission, retain the receipt and tamper evidence and show the physical interaction. Defer perfboard transfer, Dabao-to-ESP32-C6 UART, Seeker, Solana badge, OpenSK, enclosure, and GPIO fixtures until after Berlin. The separate ESP32-C6 board completed its standalone USB-powered BLE loopback. [BLE evidence](evidence/esp32c6_ble_proof.txt), [Perfboard procedure](PERFBOARD_GUIDE.md), [Hardening backlog](deferred/RESILIENCE_TODO.md)

## Hardware OWC Demo Budget & Rehearsal Rules

The one-way counter (OWC) stores authorized x402 amounts on Dabao. The latest December 10 reading on slot `128` was 4,510 ticks ($45.10 in local fixture authorizations). This leaves zero automatic 5¢ approvals. The next quote will require physical review. The live external integrations used zero x402 ticks. Use fresh simulator state to demonstrate automatic 5¢ approval. [Latest bench evidence](LAB_LOG.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet), [Policy](PROTOCOL.md#risk-policy-and-review)

The 100-tick ceiling triggers manual review on epoch 1 (slot `128`). On branch `feat/bit-playdate-opencode`, `signet-vault` rotates `SIGNET_SPEND_OWC_OFFSET` to unused application slot `129` with `policy_epoch = 2` and a `$5.00` autonomous `T0` ceiling (`500` ticks = `100× $0.05` runs) while keeping slot `128` historical evidence untouched and preserving the `10,000`-tick RRAM wear limit. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota)

## Project milestones

The working dates are December 15, 2026, 21:00 ET for the CrossBar submission and January 17, 2027 for the next LMU project milestone. Confirm the LMU assessment date against the course schedule. [Sprint 2 and hardening roadmap](deferred/ROADMAP.md)

## Run a direction review

In a new Signet session, paste this prompt. Attach or point to the original prompts and relevant session transcripts when they are outside the current workspace.

> Use $signet-project-review to review the current Signet demo and direction against Gabriel’s master prompt. Read my original prompts, inspect the current checkout and latest evidence, and identify the biggest gap between the demo and the real product. Compare the smallest viable options and propose one end-to-end proof with an observable pass and fail.

The [review skill](../.agents/skills/signet-project-review/SKILL.md) holds the procedure. Update this context when the direction changes and record the verification in the [lab log](LAB_LOG.md).
