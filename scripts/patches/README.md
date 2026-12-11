# Dabao Xous patch bundle

The `signet` target in `scripts/flash_dabao.sh` applies both patches temporarily, builds the matched system and app images, verifies their process layout and UF2 payloads, and restores Xous on exit. Physical updates require `--full`. Run only `--build-only` for software verification.

| Patch | Root cause and exact change |
|---|---|
| `dabao-usb-irq-mask.patch` | CDC serial buffer updates could be interrupted by both the hardware and software USB IRQ paths. Nested driver writes then restored a hardcoded enable mask and cleared pending events. Mask both IRQ paths around serial buffer updates; save and restore the prior driver mask without clearing pending events. |
| `dabao-keystore-acl.patch` | The upstream Dabao service permits any connected caller to access application keys and counters. Check the kernel-authenticated sender PID before reading/writing app index `140` (physical `384 + 140 = 524`) or reading/incrementing OWC `129`. Deny missing/other PIDs before storage access, return `AppKey::AccessDenied` or the existing `OneWayErr::OutOfBounds`, and reserve PID `9` in the kernel allocator after vault exit. |

The ACL is scoped to the verified Signet image pair: six system services occupy PIDs `2–7`, `signet-comms` is `8`, and `signet-vault` is `9`. The loader merges detached `IniF` records and assigns PIDs in order (`loader/src/phase1.rs`, `phase2.rs`). `verify_dabao_images.py` checks the exact process tables/counts, ordered records and executable entry points, and the UF2 payloads before accepting a build. Ownership is never learned from a request, name registration, or connection race. The trusted build and authentic, matched boot images are prerequisites; this is not remote firmware authentication.

The ACL canonicalizes app indices with checked addition and bounds before comparing physical slot `524`; OWC offsets must be below `256`, without truncation or modulo. Index `524` is not a second API spelling for the protected key: upstream adds the application base, so it addresses physical `908`. AES operations use a derived master key rather than app slots. Bootwait targets its own system counter. These paths do not alias the protected resources. Other valid app slots/counters retain their upstream behavior. Layout drift aborts keystore startup.

To reproduce the IRQ symptom on a bench image, enable OLED framebuffer telemetry, close other serial clients and count complete `ui_tick` lines and framebuffer lengths during a passive capture. The unpatched driver produced 25 malformed lines and seven parsed ticks in three seconds. The paired IRQ update produced nine complete 2,048-character frames and zero malformed lines in five seconds. [December 11 captures](../../docs/archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-11--dabao-usb-heartbeat-timeout-after-framebuffer-flash)

The December 11 OLED stream exposed a separate scheduling risk after the live USB IRQ update: only 8/9 fresh `doctor` calls succeeded. A `try_lock` telemetry writer could reacquire the whole-line mutex ahead of a waiting reply. `signet-comms` now announces pending replies and drops new telemetry at frame boundaries until replies finish. A started line still finishes, including a retained partial tail. The host already skips interleaved `ui_tick` frames; it now checks the original deadline even while consuming buffered lines. Fresh `doctor` uses the same tty open for configuration and ping, avoiding a close/reopen interval during telemetry. These software diagnoses do not prove the historical silicon failure had one cause.

Reproduce the software checks from the Signet root:

```bash
python3 scripts/patches/check_dabao_patches.py
rustc --edition 2021 --test dabao-app/signet-comms/src/ndjson_tx.rs -o /tmp/signet-ndjson-tx-tests
/tmp/signet-ndjson-tx-tests
cargo test --locked -p host-proxy --lib transport::tests
cargo test --locked -p host-proxy --test end_to_end
./scripts/flash_dabao.sh signet --hw-all --build-only
```

**COMPILED / SIMULATED:** ACL policy tests cover owner, non-owner, missing PID, unrelated slots, invalid indices, and overflow/alias candidates. TX tests cover whole-line framing, pacing, backpressure, disconnects, and explicit reply priority. Linux PTY tests exercise 25 fresh CLI doctor heartbeats under continuous 2,048-hex-digit OLED telemetry with simultaneous host requests. These are policy/transport proofs, not a physical attacker-process test.

**Verified 2026-12-11:** the patch check (3 ACL tests), standalone TX tests (8), focused host transport tests (7), formatting/syntax checks, and `signet --hw-all --build-only` exited `0`. The build emitted zero Signet warnings (upstream locale discovery warnings remain), accepted the paired PID layout, and left Xous clean. A concurrent build was rejected before staging with the expected exit `2`.

**PENDING ON SILICON:** authorize a full paired-image flash; verify normal boot, 20 fresh `ping`/`doctor` cycles with OLED activity, vault key/counter reads, denial to a distinct co-loaded caller, no protected state change after denied requests, and PID non-reuse after vault exit. No flash or hardware counter increment was performed for this software change. Developer-image replacement, extraction, kernel compromise, fault injection, and side channels remain outside this ACL proof.
