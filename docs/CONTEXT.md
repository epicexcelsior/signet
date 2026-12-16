# Signet current context

Signet is a physical approval firewall for sandboxed AI agents. The agent has no protected credentials; a trusted host gateway performs an action only after verifying Dabao’s signed approval. [Boundaries](THREAT_MODEL.md) · [Run it](SANDBOX_GATEWAYS.md) · [Next milestones](ROADMAP.md)

## Active Stage Gate

**December 16.** Keep the release local pending approval. Review the 2:16.5 film and source package together. The 39.5-second cut is a supplemental teaser. [Film and software checks](LAB_LOG.md#december-12-desk-submission-checks)

**COMPILED / SIMULATED, Dec 16.** [Sandboxed OpenCode](LAB_LOG.md#december-16-opencode-startup) reached push review in 34.08 seconds with file watching disabled. Restart Mission Control to load the rebuilt proxy.

**COMPILED / SIMULATED, Dec 16.** The [OLED boot reveal](LAB_LOG.md#december-16-oled-boot-reveal) runs before vault registration. Allow three extra seconds before the first host request. Physical timing remains **PENDING ON SILICON**.

**COMPILED / SIMULATED, Dec 16.** Mission Control’s Enclosure view and [static sheet](../cad/exploded.svg) use [Hero v3](../cad/README.md#exploded-diagram-judge-materials). The December 14 log describes the earlier model. Physical fit remains **PENDING ON SILICON**. [Verification](LAB_LOG.md#december-16-release-checks)

**LIVE ON SILICON / EXTERNALLY VERIFIED · December 12.** OpenCode in bubblewrap → local Kev advice → physical Dabao T2 approval → exact GitHub commit → verified audit. The next bench gate is a distinct-caller keystore test on an identified image pair. [Live run](LAB_LOG.md#december-12-live-opencode-push) · [Demo](DEMO.md) · [Reproduce](SANDBOX_GATEWAYS.md#prove-one-agent-push)

| State | Evidence |
|---|---|
| **LIVE ON SILICON / EXTERNALLY VERIFIED** | December 10 GitHub push, issue read/comment, public disposable ntfy delivery and finalized 0.001 SOL Devnet transfer; three DENY cases blocked writes. December 11 actual local Kev-0.8B advice plus physical T2 approval released a dashboard-triggered GitHub push, independently checked through GitHub’s API. [Verified baseline](LAB_LOG.md#verified-baseline-december-911-2026) |
| **LIVE ON SILICON** | OLED, dial, buttons, piezo, STOP, pinned secp256k1 receipts, x402 fixture signing/accounting and audit tamper rejection. Fresh USB opens passed 20/20 with idle gaps and 20/20 back-to-back. [USB and STOP evidence](LAB_LOG.md#december-12-usb-and-stop) |
| **COMPILED / SIMULATED** | The desk check reran the host suite and verified the recorded receipt. Baochip BIO RTL reproduced the checked-in dial firmware’s detent and bounce behavior. The paired-image ACL checks cover app key 140 and counter 129 for PID 9. [Desk checks](LAB_LOG.md#december-12-desk-submission-checks) · [Patch scope and commands](../scripts/patches/README.md) |
| **PENDING ON SILICON** | Denial to a distinct Xous caller on a matched image pair remains the next bench proof. The perfboard transfer and enclosure fit are deferred. [Physical acceptance](LAB_LOG.md#next-physical-evidence) |

Use the wired `signet --hw-all` build over USB-C. ESP32-C6 standalone BLE loopback is proven separately; host BLE and relay features are opt-in. The PC11/PB3 header lacks native UART and has no existing BIO UART implementation, so `hw-ble-uart` remains deferred. [Bridge boundary](../esp32c6-bridge/README.md)

## Hardware OWC Demo Budget & Rehearsal Rules

The current vault uses **policy epoch 2**, hardware OWC slot **129**, a **$5.00 autonomous T0 ceiling** (500 one-cent ticks), and a 10,000-tick hardware wear limit. Historical slot 128 remains untouched; its last recorded epoch-1 reading was 4,510 ticks ($45.10 in fixture approvals). Read the current slot after the matched-image update rather than assuming it is unused. [Counter design](ADR.md#adr-005--hardware-one-way-counters-for-cumulative-x402-spend-quota)

Use fresh simulator state for automatic-payment rehearsals. Generic policy and CLI simulator defaults remain epoch 1 with a $1.00 ceiling. Mission Control’s simulator overrides its cap to $5.00 for the demo, but its spend is disposable memory, not hardware epoch-2 state. Git, issue, webhook and Solana approvals consume zero x402 ticks. These fixture authorizations do not prove USDC chain settlement. [Protocol](PROTOCOL.md#risk-policy-and-review)

## Sources of truth

[Lab log](LAB_LOG.md) owns verification; [protocol](PROTOCOL.md) owns wire and policy contracts; [pinout](HARDWARE_PINOUT.md) owns wiring; [threat model](THREAT_MODEL.md) owns security limits; [roadmap](ROADMAP.md) owns future scope. Historical pending statements are dated evidence, not current plans. The [project review skill](../.agents/skills/signet-project-review/SKILL.md) owns direction-review procedure.
