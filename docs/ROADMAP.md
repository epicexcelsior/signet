# Signet roadmap

Make one physical control useful for real agent actions, then study whether people understand and use it. [Current evidence](CONTEXT.md) and [lab results](LAB_LOG.md) distinguish working behavior from plans.

## Now — CrossBar Hackathon

Target engineering freeze on Saturday, December 12. Submit by **Tuesday, December 15, 2026, 21:00 ET / Wednesday, December 16, 03:00 CET**. Live judging runs December 15–18. These are working event dates; verify the organizer schedule before submission.

1. Verify the Baochip-1x firewall with matched keystore ACL and Corigine IRQ images, 20/20 fresh USB starts, physical rejection and STOP, and one OpenCode → Kev → Dabao → GitHub run with an independently checked commit and pinned audit. [Physical acceptance](SANDBOX_GATEWAYS.md#saturday-silicon-check)
2. Transfer the verified circuit to perfboard and verify it again. Print a simple Bambu case only after the fit is established. [Perfboard](PERFBOARD_GUIDE.md) · [Enclosure](../cad/README.md)
3. Prepare the public repository and a two-minute demonstration: agent action, physical decision, external result, receipt. Keep credentials private and rotate the public disposable notification destination before live use. [Secret audit](SECRET_AUDIT.md)

## Next — LMU SWH, December 16, 2026 → January 17, 2027

Confirm the January 17 assessment date against the course schedule. Build the next small slice around the same wired device.

- Bring the Rust ESP32-C6 relay beyond standalone BLE loopback. PC11/PB3 have no native UART and no existing BIO UART; design and test a BIO link before enabling `hw-ble-uart`. Host BLE/relay stays explicit opt-in. [Bridge](../esp32c6-bridge/README.md)
- Make DENY’s Speak-to-Steer path useful for redirecting an agent while preserving signed denial semantics.
- Finish case v1 before the December 24 Weihnachtspause; use January 7–14 for v2 fit and interaction revisions.
- Run a small developer HCI study of review, denial, STOP and understanding of model advice versus physical authority. Report observed behavior and limitations rather than claiming broad usability.

## Long term — Physical autonomy controller

Explore bounded leases for repeated low-risk actions, one-way AI escalation advice, and controllers shared across agents and machines. Keep exact-action review as the reference behavior. Native Ed25519 and Baochip hardware public-key-engine signing need separate cryptographic and bench proof; current Solana signing remains on the trusted host.

### Silicon hardening

Evaluate voltage-glitch reset policy only after power is stable. Upstream `paranoid_mode()` changes voltage detector masks; the boot policy can erase secrets above its attack-count threshold. PKE clock skipping applies to the hardware engine, not current software `k256` signing. [Upstream hardening](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/libs/bao1x-hal/src/hardening.rs)

OpenSK FIDO2 needs a real persistent-store backend: Dabao has no PDDB allocation, and Baosec’s Xous storage shim is unimplemented. Evaluate reserved wrapped RRAM application slots or external QSPI NOR before a port. [Storage shim](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/apps-baosec/vault2/src/env/xous/storage.rs) · [Dabao map](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/libs/bao1x-api/src/offsets/dabao.rs)

Park Heltec LoRa, Seeker, and the Solana badge until a concrete user action justifies each path.
