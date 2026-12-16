# Signet repository rules

Start with [the active stage and next proof](docs/CONTEXT.md#active-stage-gate). Before changing code or pins, also read the [protocol](docs/PROTOCOL.md), [pinout](docs/HARDWARE_PINOUT.md), and [trust boundaries](docs/THREAT_MODEL.md).

For a milestone, demo direction review, or request to apply the Signet master prompt, use the [Signet project review skill](.agents/skills/signet-project-review/SKILL.md).

## Dabao safety

- Use 3.3V logic and common ground. Unplug USB-C before changing wiring. Leave the reserved pins `PB13`, `PB14`, `PC13`, `PB11`, `PB12`, and `PB4` untouched. The [wiring tables](docs/HARDWARE_PINOUT.md) own pin assignments.
- Verify Xous, Baochip, and BIO registers, traits, IPC opcodes and slot offsets in `_refs/` before editing embedded code. Use `signet_oled::wait_for_hal()` before `Hal::new()`, `IoxHal::new()`, or `Ssd1309::init()` in detached apps.
- Use `./scripts/flash_dabao.sh`. Run `sync` and cleanly unmount `BAOCHIP` before pressing `PROG` or `RESET`. Keep the board connected throughout a `boot1` update. [Dabao build and flash runbook](.agents/skills/signet-dabao-bringup/SKILL.md)

## 3. Lab Bring-Up & Mentor Mode

Test one new peripheral at a time. Use the [bring-up sequence](docs/HARDWARE_PINOUT.md#monday-bring-up) for the unified `bench-all-smoke` check or an isolated smoke image. Before powering a new circuit:

1. Confirm the 3.3V supply and shared ground.
2. Check each signal against the pinout, including the reserved pins.
3. Name the first observable pass or fail signal.

## 4. Engineering Quality & Scope Hygiene

- Follow the [active stage gate](docs/CONTEXT.md#active-stage-gate). A new path needs a specific user action and observable outcome. Build one complete slice before expanding it. Reuse the current protocol, tooling and runbooks where they fit.
- Prove each behavioral change using the relevant locked Cargo checks, RTL simulation, or bench test. Preserve failing cases and fix their cause. Use the simulator for payment rehearsals. [Hardware spend budget](docs/CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)
- Update [current status](docs/CONTEXT.md) and the [lab log](docs/LAB_LOG.md) after engineering or bench work. Mark each result **COMPILED / SIMULATED**, **LIVE ON SILICON**, or **PENDING ON SILICON** and record the commands and exit codes. Link to evidence from status and handoffs.

## Git and handoffs

Use small conventional commits for verified milestones. Keep unattended work on its feature branch through review. Push only when explicitly authorized. Preserve test assertions, lockfiles, and existing work. Keep secret material, audit databases, virtual environments, and generated UF2 files out of commits. Check `git status` after committing and regenerate the local handoff on the verified checkout.
