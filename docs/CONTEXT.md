# Signet current context

Signet is a physical approval firewall for sandboxed AI agents. The agent has no protected credentials; a trusted host gateway performs an action only after verifying Dabao’s signed approval. [Boundaries](THREAT_MODEL.md) · [Run it](SANDBOX_GATEWAYS.md) · [Next milestones](ROADMAP.md)

## Active Stage Gate

[December 12–14 bench card](LAB_WEEKEND.md) · [Preparation evidence](LAB_LOG.md#december-12-lab-preparation). Keep the wired image stable through the carrier transfer. Test the loose controls at lid thickness first and leave the C6 disconnected.

**LIVE ON SILICON / EXTERNALLY VERIFIED · December 12.** OpenCode in bubblewrap → local Kev advice → physical Dabao T2 approval → exact GitHub commit → verified audit. The next bench gate is a distinct-caller keystore test on an identified image pair. [Live run](LAB_LOG.md#december-12-live-opencode-push) · [Demo](DEMO.md) · [Reproduce](SANDBOX_GATEWAYS.md#prove-one-agent-push)

| State | Evidence |
|---|---|
| **LIVE ON SILICON / EXTERNALLY VERIFIED** | December 10 GitHub push, issue read/comment, public disposable ntfy delivery and finalized 0.001 SOL Devnet transfer; three DENY cases blocked writes. December 11 actual local Kev-0.8B advice plus physical T2 approval released a dashboard-triggered GitHub push, independently checked through GitHub’s API. [Verified baseline](LAB_LOG.md#verified-baseline-december-911-2026) |
| **LIVE ON SILICON** | OLED, dial, buttons, piezo, STOP, pinned secp256k1 receipts, x402 fixture signing/accounting and audit tamper rejection. Fresh USB opens passed 20/20 with idle gaps and 20/20 back-to-back. [USB and STOP evidence](LAB_LOG.md#december-12-usb-and-stop) |
| **COMPILED / SIMULATED** | Host firewall/sandbox checks, framebuffer rendering and reply priority; Linux duplex PTY regression verifies 25/25 fresh doctor cycles under OLED traffic. Paired-image ACL implementation protects app key 140 and counter 129 for PID 9. [Freeze checks](LAB_LOG.md#december-11-freeze-checks) · [Patch scope and commands](../scripts/patches/README.md) |
| **PENDING ON SILICON** | Full paired ACL/USB flash and caller-denial test; perfboard transfer and enclosure fit. [Saturday check](SANDBOX_GATEWAYS.md#saturday-silicon-check) |

Use the wired `signet --hw-all` build over USB-C. ESP32-C6 standalone BLE loopback is proven separately; host BLE and relay features are opt-in. The PC11/PB3 header lacks native UART and has no existing BIO UART implementation, so `hw-ble-uart` remains deferred. [Bridge boundary](../esp32c6-bridge/README.md)

## Hardware OWC Demo Budget & Rehearsal Rules

The current vault uses **policy epoch 2**, hardware OWC slot **129**, a **$5.00 autonomous T0 ceiling** (500 one-cent ticks), and a 10,000-tick hardware wear limit. Historical slot 128 remains untouched; its last recorded epoch-1 reading was 4,510 ticks ($45.10 in fixture approvals). Read the current slot after the matched-image update rather than assuming it is unused. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota)

Use fresh simulator state for automatic-payment rehearsals. Generic policy and CLI simulator defaults remain epoch 1 with a $1.00 ceiling. Mission Control’s simulator overrides its cap to $5.00 for the demo, but its spend is disposable memory, not hardware epoch-2 state. Git, issue, webhook and Solana approvals consume zero x402 ticks. These fixture authorizations do not prove USDC chain settlement. [Protocol](PROTOCOL.md#risk-policy-and-review)

## Sources of truth

[Lab log](LAB_LOG.md) owns verification; [protocol](PROTOCOL.md) owns wire and policy contracts; [pinout](HARDWARE_PINOUT.md) owns wiring; [threat model](THREAT_MODEL.md) owns security limits; [roadmap](ROADMAP.md) owns future scope. Historical pending statements are dated evidence, not current plans. The [project review skill](../.agents/skills/signet-project-review/SKILL.md) owns direction-review procedure.
