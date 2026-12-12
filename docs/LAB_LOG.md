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

## December 12 live OpenCode push

**LIVE ON SILICON / EXTERNALLY VERIFIED.** Host `d427929` launched the USB dashboard with a GitHub-only live configuration and local `jaredpalmer/kev-0.8b@v1.0`. OpenCode ran inside bubblewrap, read Issue #1 through the gateway and updated only `SIGNET_OPENCODE_DEMO.md`. Kev chose allow (41.92% choice probability, risk 55/100). The policy floor held at T2. Dabao streamed five review pages and an OK press, then issued ALLOW at epoch 2 with zero x402 spend.

- `gh api repos/epicexcelsior/signet-demo/commits/main` exited `0` before and after the push. GitHub advanced from `aa0bf3c9c383e2958914e40ec55812ea5d1b1722` to [the reviewed commit](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae) with that parent.
- Pinned `verify-log` verified one signed entry, exit `0`. Audit head `59de65a90562e58f9cf17ec269f533597e30392a56ba2529db2d48fc9d385a66`. The [public receipt](evidence/opencode_github_receipt.json) contains the challenge ID, signer, digest and signature. `python3 -B scripts/verify_crypto_independent.py --opencode-receipt` verified the signature and rejected a changed commit, exit `0`.
- The later webhook request was blocked because the test configuration omitted its URL. The dashboard now skips that request for GitHub-only demos. The [live verifier](SANDBOX_GATEWAYS.md#prove-one-agent-push) matched the saved review and final snapshots, signed audit and GitHub read (exit `0`). This recording predates per-run IDs. Replay used `--allow-legacy-run-id` and the observed starting SHA. Session, challenge ID and commit link the host observations. The device signs the approval and action digest.
- A separate T3 force push to a local disposable remote passed physical review. The verified signed entry and the remote both corresponded to `9d3b9ef4e78c1aa0936ea3c04672c4d1eb6a7402`.

## December 12 USB and STOP

- **LIVE ON SILICON.** The previous host passed consecutive opens but only 13/20 after idle. A continuous 64-second observation saw 134 valid OLED frames and 13/13 heartbeats. A short wait or the first available frame alone failed to establish readiness. Discarding queued input for 2.2 seconds within the 3-second deadline passed 20/20 fresh `doctor` processes spaced 0.8–2.3 seconds apart. The release binary then passed the [20-process loop](SANDBOX_GATEWAYS.md#flash-and-test-fresh-starts) without retries, exit `0`, armed throughout and zero spend. This mitigates startup loss. The precise firmware cause remains unresolved.
- **LIVE ON SILICON.** A T3 scratch force push timed out with a verified signed TIMEOUT. A fresh request for candidate `634f598b096780a1b6a656a216f4f32af0641f47` then met physical STOP. The board streamed the stopped screen. The host recorded unsigned KILL_SWITCH and the signed audit head stayed fixed. `git --git-dir=<scratch>/remote.git show-ref` returned `a48a246a6a3d215ec3c5ea4be085f280619bff99` for main before and after (exit `0`).
- **LIVE ON SILICON.** An immediate post-review heartbeat timed out after both rejections. The rebuilt dashboard retained its initial descriptor and resumed regular heartbeat cadence after review. Local Kev timed out on the next scratch push and policy retained T2. Physical DENY yielded a pinned signed rejection (`verify-log`, exit `0`), unchanged branch and a healthy connection. The CPU model then measured 2.54 seconds cold and 0.57–1.07 seconds warm. Mission Control now permits up to four seconds for local HTTP inference. A fresh simulator request reached real Kev and retained T3.
- **COMPILED / SIMULATED.** `CARGO_NET_OFFLINE=true cargo build --release --locked -p host-proxy --bin signet-proxy` and `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` exited `0`. All eight stages passed, including 165 Rust tests, five live verifier tests and seven HAL startup barriers. Regression coverage includes stale startup data, post-review heartbeat timing, no-op Git pushes, receipt tampering and OpenCode actions with and without a configured webhook.

## Next physical evidence

**PENDING ON SILICON.** Confirm matched-image boot and denial to a distinct Xous caller, then retest the wired assembly after transfer to perfboard. [Acceptance procedure](SANDBOX_GATEWAYS.md#saturday-silicon-check)

## December 12 lab preparation

**COMPILED / SIMULATED.** [Bench card](LAB_WEEKEND.md) for the socketed transfer. No device writes or new external actions.

- `CARGO_NET_OFFLINE=true ./scripts/check_all.sh` exited 0, including 165 Rust tests, five demo verifier tests, formatting, Clippy, simulated approvals, rejection and tamper checks. `cargo test --locked -p host-proxy --test end_to_end` passed 30 tests (exit 0, also included in the workspace total). `python3 -B scripts/verify_crypto_independent.py --opencode-receipt` verified the recorded approval and rejected a different commit (exit 0).
- The [C6 offline commands](../esp32c6-bridge/README.md) built both locked firmware variants and passed nine framing tests (exit 0). The scanner regression command exited 1 before the fix and 0 after (two tests). A name arriving before the service UUID now leaves discovery active. `cargo test --offline -p host-proxy --locked ble_transport::tests` passed seven tests (exit 0).
- [OpenSCAD exports and dimensions](../cad/VALIDATION.md#2026-12-12--control-coupon) passed (exit 0). Python CSV comparison of the two mirrored header maps against `_refs/dabao/docs/pinout/pins.csv` matched all 64 entries (exit 0). Rendered the [identity studies](brand/studies.svg) with CairoSVG and inspected all three marks.

**PENDING ON SILICON.** Distinct-caller keystore rejection, printed fit, carrier continuity, post-transfer USB controls and STOP, and a fresh standalone C6 check. No Dabao radio link exists.
