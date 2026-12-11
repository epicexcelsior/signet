# Signet applications for CrossBar Dabao

## Bring-up smoke images

| Step | App | First observable signal |
|---|---|---|
| 2 | `oled-smoke` | **PASSED on live silicon (2026-12-07 & 2026-12-08 on full 830-pt breadboard).** The SSD1309 shows the animated SIGNET boot splash and then the SPI2 status screen with a wave at about 14 frames per second. |
| 3 | `buttons-piezo-smoke` | With the verified Step 2 OLED connected, press and release `BTN_OK` (`PC7`) or `BTN_DENY` (`PB1`) to see live `OK`/`DENY` events on the OLED and 1 Hz/event serial log. Hold OK for more than 800 ms to see `OK HOLD`. The `PB2` piezo plays distinct confirm (2 kHz / rising 2→2.6 kHz) and danger (800→520 Hz) chimes. |
| 4 | `encoder-switch-smoke` | With the verified OLED connected, turn `ENC_A`/`ENC_B` (`PC10`/`BIO26`, `PC9`/`BIO25`) to see live BIO `+1`/`−1` scrolling while armed and serial `CW pos=…`/`CCW pos=…` + 1 Hz heartbeat. The red toggle (`PC8`) reports `ARMED` when closed to GND (`LOW`); opening it (`HIGH`, including unwired) instantly shows the OLED `KILL_SWITCH` lock. |
| 3+4 | `bench-all-smoke` | **PASSED LIVE ON SILICON (2026-12-09)** on the unified 830-pt breadboard: `OK`, `OK HOLD`, `DENY`, piezo confirm/danger chimes, red toggle `KILL_SWITCH`/`ARMED`, and BIO Core 0 CW/CCW turns. The guided OLED checklist initializes OLED first (`1/4`..`4/4`), then shows live `[X]` checkmarks and 1 Hz USB-CDC telemetry. |

Use the [Dabao pinout and bring-up order](../docs/HARDWARE_PINOUT.md#monday-bring-up). Step 3 and Step 4 pinouts are locked and passed live alongside the verified Step 2 OLED on the unified 830-point breadboard (2026-12-09). On the unified breadboard, use `bench-all-smoke` to repeat the checks (`./scripts/flash_dabao.sh bench-all-smoke` + `python3 scripts/serial_peek.py --seconds 45`). Whenever wiring from scratch or isolating a hardware fault, fall back to single-subsystem isolation: `buttons-piezo-smoke` (with Step 4 parts off-board) or `encoder-switch-smoke` (with Step 3 controls disconnected), verifying serial events with `python3 scripts/serial_peek.py --seconds 10`. All three Step 3/4 smoke apps retain the verified OLED for live feedback and stream events plus 1 Hz heartbeats over a configured USB-CDC connection; both `encoder-switch-smoke` and `bench-all-smoke` load the checked-in quadrature firmware onto BIO Core 0 and use FIFO0 at a target sample rate of 20 kHz with 16 samples of debounce.

## Integrated image

**Sprint 1 Step 5 PASSED LIVE ON SILICON (2026-12-09)** on Dabao `HMV91R` with `signet --hw-all` + `./scripts/berlin_demo.sh --usb /dev/ttyACM0`: `git push --force origin main` T3 DENY on OLED + `PB1` (bare remote SHA unchanged); `/api/quote` `$0.05` T0 ALLOW with a 65-byte EIP-3009 signature and hardware OWC slot `128` `0 → 5` ticks; `/api/trap` `$45.00` T3 DENY. `verify-log` verified all 3 signed rows and rejected a 1-byte tampered copy. The hardware-provisioned compressed secp256k1 public key is `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b` (app key `140`, absolute RRAM slot `524`). [Silicon evidence](../docs/LAB_LOG.md)

**`PENDING ON SILICON`:** Perfboard transfer and post-solder USB checks. The physical mid-prompt `PC8` override passed on 2026-12-10. Use `./scripts/berlin_demo.sh --sim` to rehearse automatic signing with a fresh budget. [Bench evidence](../docs/archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-10--berlin-bench-physical-stop-during-git-review), [Perfboard guide](../docs/PERFBOARD_GUIDE.md), [Current hardware budget](../docs/CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)

- `signet-comms` handles USB-CDC, bounds NDJSON frames, and requires a version-matched ping within the past three seconds to forward a challenge.
- `signet-vault` evaluates policy, owns the signing key in application slot 140 and the epoch-2 spend counter at `APP_OWC_BEGIN + 1` (offset `129`), and signs approved EIP-3009 authorizations. A counter read or commit fault disables signing until the next vault start.

| Vault feature | Behavior |
|---|---|
| Default | The vault is disarmed and returns unsigned `KILL_SWITCH` receipts. |
| `hw-oled` | Enables the SPI2 display for boot, idle status, physical review, and challenge results. |
| `hw-controls` | Enables the live stop switch, OK and DENY, piezo, and BIO encoder. Includes `hw-oled` and requires successful rendering for interactive approvals. The physical switch takes precedence over simulated arming. |
| `dev-sim-armed` | Enables simulated arming for bench T0 requests when hardware controls are disabled. |

The integrated vault requires a fresh three-second host heartbeat when accepting any challenge, bounds autonomous T0 signing by that heartbeat, and allows interactive T1–T3 human review up to `req.ttl_ms` while continuously polling the stop switch. T1 accepts an OK tap or hold. T2 requires reviewing every page and then holding OK. T3 requires reviewing every page, selecting each confirmation digit with the encoder and OK, and pressing OK again to submit. DENY ends a pending review.

The Signet build temporarily patches upstream Xous to restrict reads and writes of app key `140` (physical slot `524`) and reads/increments of OWC `129` to the kernel-authenticated sender PID `9`. The paired system and app images assign PID `9` to `signet-vault`; the build checks that exact process layout before accepting the artifacts. The kernel reserves PID `9` against reuse after a vault exit. No client registration or first request establishes ownership. Other application slots retain upstream behavior. [Patch scope and tests](../scripts/patches/README.md)

**COMPILED / SIMULATED; PENDING ON SILICON:** The ACL needs a full paired image update, a normal boot, and positive vault/negative caller bench checks. It does not authenticate arbitrary firmware: the trusted build, boot image authenticity, and deployment of the matched images remain prerequisites. Developer-mode key extraction and side-channel limits still apply. [Threat model](../docs/THREAT_MODEL.md). [Current scope](../docs/CONTEXT.md#active-stage-gate)

## Build in a clean `xous-core` checkout

Install the Xous target standard library for Rust `1.100.1`. From the Signet root, use the helper so the USB IRQ and keystore ACL patches, copied app paths, and paired-image verification remain together:

```bash
./scripts/flash_dabao.sh signet --hw-all --build-only
python3 scripts/patches/check_dabao_patches.py
```

The helper refuses tracked changes in `_refs/xous-core` and existing staging directories, then restores its temporary patches, Cargo files, and app copies on exit. UF2 artifacts remain under `_refs/xous-core/target/riscv32imac-unknown-xous-elf/release/`. Never include `dabao-console` with `signet-comms`; they compete for the single USB serial receive hook.

Physical Signet updates require the helper's `--full` flag to copy `loader.uf2`, `xous.uf2`, and `apps.uf2` together. Obtain authorization before flashing. The helper runs `sync` and cleanly unmounts `BAOCHIP` before prompting for `PROG`. Do not deploy the ACL app image by itself against an older system image. [Dabao build and flash runbook](../.agents/skills/signet-dabao-bringup/SKILL.md)
