# Signet roadmap

Make one physical control useful for real agent actions, then study whether people understand and use it. [Current evidence](CONTEXT.md) and [lab results](LAB_LOG.md) distinguish working behavior from plans.

## Now · CrossBar Hackathon

Submit by **Tuesday, December 15, 2026 at 21:00 ET** (**Wednesday, December 16 at 03:00 CET**). The form asks for a public source repository, a 2–3 minute board demo video and build/run instructions. CrossBar asks shortlisted teams about a ten-minute call and availability on December 16–17. Winners are announced December 18. [Event](https://crossbar-inc.com/pages/dabao-hackathon) · [Submission form](https://crossbar-inc.com/pages/dabao-submit)

**Completed — December 12, 2026:** one continuous sandboxed OpenCode → local Kev → physical Dabao T2 ALLOW → live GitHub push, with the exact commit independently verified. The [public signed receipt](evidence/opencode_github_receipt.json) can be checked offline; the [recorded demo](DEMO.md) replays the captured hardware telemetry. The later webhook request was blocked by missing configuration. [Exact GitHub commit](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae)

1. Review the local 2:16.5 submission film and candidate source package from the wired prototype. Keep the 39.5-second teaser as supplemental material. Proceed with publication and submission only after explicit approval. [Review card](LAB_WEEKEND.md) · [Secret audit](SECRET_AUDIT.md)
2. When lab access resumes, verify denial to a distinct Xous caller on an identified matched image pair. Repeat the USB checks after any firmware update. [Next physical evidence](LAB_LOG.md#next-physical-evidence) · [Paired-image procedure](../scripts/patches/README.md)

The submission uses the breadboard proof. Enclosure measurements, printing and perfboard transfer can resume as separate lab work. [Deferred hardware work](LAB_WEEKEND.md#deferred-hardware-work)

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
