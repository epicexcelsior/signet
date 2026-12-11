# Signet lab log

Current engineering evidence belongs here. Earlier observations, commands and dated limitations remain in the [December bring-up archive](archive/LAB_LOG_BRINGUP_2026_12.md). [Context](CONTEXT.md) owns current status; [roadmap](ROADMAP.md) owns future work.

## Verified baseline: December 9–11, 2026

- **LIVE ON SILICON.** Unified OLED, encoder, OK/DENY, piezo and fail-closed STOP passed. Signed x402 fixture policy, monotonic accounting, pinned receipts and tamper rejection passed. These were fixture authorizations, not settled USDC. [December 9 proof](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c)
- **LIVE ON SILICON / EXTERNALLY VERIFIED.** December 10 sandbox run: three physical denials blocked writes; four physical approvals released a GitHub push, issue comment, public disposable ntfy notification, and finalized 0.001 SOL Devnet transfer. Seven signed receipts verified; x402 spend stayed at 4,510 historical ticks. [Commands and external evidence](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet)
- **LIVE ON SILICON / EXTERNALLY VERIFIED.** December 11 local Kev-0.8B said `allow`; the gateway retained T2, Dabao signed physical approval, and an independent GitHub API read matched the reviewed commit. This was the dashboard-triggered push. [Kev/GitHub proof](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-11--local-kev-with-usb-mission-control)
- **LIVE ON SILICON.** Full USB IRQ image update restored complete OLED frames. Later app/host revisions passed only 8/9 fresh `doctor` calls; startup reliability remained intermittent. [USB diagnosis](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-11--dabao-usb-heartbeat-timeout-after-framebuffer-flash), [8/9 result](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-11--oled-review-and-live-inspector)

## December 11 freeze checks

**COMPILED / SIMULATED.** The following checks exited `0` with Cargo offline.

- `cargo test --locked -p host-proxy --test end_to_end doctor` passed 25/25 fresh processes under duplex 2,048-hex-digit `ui_tick` traffic. Ten more runs passed 250/250. A single tty open removes a startup gap. Pending replies now take priority at NDJSON boundaries. The 8/9 bench observation lacked a trace to isolate its cause. [TX tests and patch commands](../scripts/patches/README.md)
- `./scripts/flash_dabao.sh signet --hw-all --build-only` applied both patches, verified the paired PID layout, emitted zero Signet warnings and restored Xous. All three ACL and eight TX tests passed. A forced build failure propagated exit `42` and restored Xous. A concurrent build was refused with exit `2`.
- `./scripts/check_all.sh` passed all eight stages including 159 Rust tests, tamper rejection and seven HAL barriers. An earlier run exposed an idle heartbeat causing HTTP 409 during reconnect. The regression test now passes with reconnect reserving the operation before waiting for the heartbeat. `cargo build --release --locked -p host-proxy --bin signet-proxy` and `cargo check --locked -p signet-proto --no-default-features` passed. Doctor now estimates the $5 hardware cap instead of the $1 simulator default.
- In `esp32c6-bridge`, `cargo build --release --locked` and the same command with `--features uart-relay` passed, along with nine standalone framing tests and seven host BLE tests using simulated peers. [Dabao pin and BIO blockers](../esp32c6-bridge/README.md)
- OpenSCAD rendered the enclosure and wafer. STEP extraction reproduced the saved measurements. [CAD evidence and outstanding fit checks](../cad/VALIDATION.md)

## December 11 late USB bench session

**LIVE ON SILICON.** Bit showed ARMED while Linux reported boot1 (6196). After sync and unmount, a UDisks mount probe failed to read the stale volume and Linux enumerated Xous (6197). The first 3000 ms doctor timed out (exit 1). A fresh run timed out at 11. A short host drain experiment also failed and was removed. With the original release binary, `python3 scripts/serial_peek.py --seconds 3` followed immediately by the [20-process test](SANDBOX_GATEWAYS.md#flash-and-test-fresh-starts) passed 20/20 (exit 0, zero spend). Cold-start reliability remains open. The running firmware revision was not independently identified.

The [local rehearsal](SANDBOX_GATEWAYS.md#rehearse-locally-with-physical-review) started in USB mode. Local Kev returned allow for a dashboard Git push. Mission Control retained T2 and the board streamed review frames. The review expired. `verify-log` with the recorded HMV91R signer pin and `--expected-min-rows 1` verified one signed TIMEOUT (exit 0). The scratch remote retained only main, the protected head matched baseline and spend stayed at zero.

## December 12 — Kev and STOP

- **LIVE ON SILICON.** The USB dashboard reported an unsigned KILL_SWITCH for a T3 force push. The previous host surfaced a signature parsing error. `verify-log` verified five other pinned entries (exit 0). The STOP response cannot authenticate a physical switch event.
- **COMPILED / SIMULATED.** Replaying that action hash against local Kev-0.8B reproduced allow (34.4% choice probability, risk 53/100). Correcting the action and tool fields yielded escalate (31.3%, risk 68/100). T3 held in both cases. A separate simulator force push with live Kev ended in DENY and an unchanged local Git head. The locked release build and offline `./scripts/check_all.sh` passed (exit 0, 161 tests), including unsigned STOP rejection.
- **LIVE ON SILICON.** The rebuilt dashboard launch timed out on its first doctor (exit 1). After a three-second passive read the launcher passed doctor and Mission Control showed USB armed and idle. Cold-start reliability and physical confirmation of the revised STOP message remain open.

## Next physical evidence

**PENDING ON SILICON.** Full matched-image ACL/USB update, repeated fresh USB starts, attacker-process keystore checks, OLED dial/DENY/STOP sweep, and one uninterrupted OpenCode → Kev → Dabao → independently verified GitHub run. Simulator and Linux PTY tests do not close these gates. Use the [Saturday check](SANDBOX_GATEWAYS.md#saturday-silicon-check) and record actual commands, exit codes, signer pin, reviewed commit, audit head and independent result here.
