# Signet Resilience & Long-Term Hardening TODO

Open follow-ups from the wired bench. See the [roadmap](../ROADMAP.md) for priorities and the [lab log](../LAB_LOG.md) for results.

## USB and startup

- Replace the upstream single 64-byte IRQ receive buffer with a bounded queue. Exercise back-to-back packets and already-buffered lines before removing [host pacing](../../crates/host-proxy/src/transport.rs). The [IRQ mask patch](../../scripts/patches/README.md) addresses a separate transmit issue.
- Test a longer bootloader USB disconnect pulse across Linux xHCI hosts. The host already detects stale bootloader enumeration. Keep [recovery steps](../../.agents/skills/signet-dabao-bringup/SKILL.md) with the flash procedure.
- Propose blocking HAL registration in upstream constructors. Keep the [seven startup checks](../../scripts/check_all.sh) until upstream guarantees readiness.
- Consider rate-limited link diagnostics for dropped frames. Never automatically resubmit an approval after timeout. A payment counter may have advanced.

## Firmware and hardware

- Bind the keystore policy to verified firmware identity across arbitrary app layouts. Review the [current scope](../THREAT_MODEL.md#trust-boundaries) before changing any boot service or detached app.
- Verify [perfboard continuity](../PERFBOARD_GUIDE.md), cable strain relief and switch clearance with the [fit wafer](../ENCLOSURE_GUIDE.md) before a full print. Evaluate a carrier PCB after the controls and connector positions stabilize.
