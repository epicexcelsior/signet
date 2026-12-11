# Bit OLED previews

**COMPILED / SIMULATED — December 11, 2026.** These ten PNGs show the shared
128×64 framebuffer at exact 4× scale, with amber `#FFB800` pixels on `#0A0804`.
The [scene renderer](../../crates/signet-proto/src/oled_scene.rs) writes SSD1309
page-order bytes directly into the hardware framebuffer. The
[preview test](../../crates/signet-proto/tests/oled_previews.rs) exports those same
bytes through a dependency-free PNG writer and verifies dimensions, checksums,
stored-deflate blocks, and lit-pixel counts.

From the repository root, regenerate and verify the images:

```sh
CARGO_NET_OFFLINE=true cargo test -p signet-proto --locked
```

The [canonical sprite tables](../../crates/signet-proto/src/bit_sprites.rs) contain
19 frames across idle, review, T3 escalation, approved, denied, and stopped states.
The renderer preserves lowercase review text and uses 60-byte review pages
(15 columns × 4 rows); pagination escapes non-ASCII and control characters without
discarding content. Review page indices in `UiTick` are one-based; idle and result
indices are zero. Animation counters wrap as `u8`; select the sprite with
`BitAnimState::frame_at`.

`UiTick` is a best-effort observation and cannot authorize an action. Optional
`dial_delta` is omitted when zero. Vault telemetry uses four RV32 scalar words,
including the selected dial characters, and drops queue-full messages. Comms owns
whole USB lines under a mutex; telemetry skips lock contention and allows at most
two 2 ms backpressure waits with an 8 ms send deadline. A partial failed line is
terminated before the next frame. Physical input polls every 5 ms between display
transfers; animation advances on 100 ms deadlines. A single bounded audio worker
plays result tones after the receipt loan has been released.

The hardware demo uses OWC slot **129**, policy epoch **2**, and a **$5.00**
cumulative autonomous cap. The shared protocol default remains epoch 1 / $1.00.

## Verification

| Check | Result / exit code |
| --- | --- |
| `CARGO_NET_OFFLINE=true cargo test -p signet-proto --locked` | 16 tests passed / 0 |
| `CARGO_NET_OFFLINE=true cargo check -p signet-proto --no-default-features --locked` | Passed / 0 |
| `CARGO_NET_OFFLINE=true cargo test --manifest-path dabao-app/signet-ipc/Cargo.toml --locked` | 2 tests passed / 0 |
| `CARGO_NET_OFFLINE=true cargo test --manifest-path dabao-app/signet-vault/Cargo.toml --locked` | 7 tests passed / 0 |
| `rustc --edition 2021 --test dabao-app/signet-comms/src/ndjson_tx.rs -o /tmp/signet-w1-ndjson-tx-tests` followed by that executable | 4 tests passed / 0 |
| `./scripts/flash_dabao.sh signet --hw-all --build-only` | Offline build passed / 0 |
| `./scripts/flash_dabao.sh TARGET --build-only`, for each of `oled-smoke`, `buttons-piezo-smoke`, `encoder-switch-smoke`, `bench-all-smoke` | All four offline builds passed / 0 each |
| `cargo fmt --all -- --check` and detached-source `rustfmt --edition 2021 --check` | Passed / 0 each |
| `file docs/oled_previews/*.png` | Ten 512×256 RGB PNGs / 0 |
| `git -C _refs/xous-core status --porcelain` | Empty / 0 |

Detached IPC/vault tests used temporary offline-generated lockfiles, excluded
from the commit. The tests cover the original receipt signatures, fail-closed
defaults, OWC wear limit, review pagination, animation deadlines, scalar packing,
USB line contention/recovery, and 100 automatic 5¢ approvals followed by T3
escalation.

The supplied `_refs/xous-core` symlink resolves protocol dependencies in the
parent checkout. Without an override, its build used the older protocol and
exited 1 on missing renderer imports. Successful builds used a temporary
`CARGO_HOME` whose `config.toml` set `paths` to this worktree's absolute
`crates/signet-proto` directory and whose `registry` and `git` caches linked to
the existing offline caches. No scripts or reference sources were changed.
Cargo warns that this path override changes dependency features; build again
after integration against the merged checkout without the override.

**PENDING ON SILICON.** No image was flashed. Verify the OLED animation cadence,
each ALPS detent and button event in host telemetry, PC8 STOP during review,
receipt delivery before the result chime, and the fresh slot-129 spend floor on
the physical board. The coordinator owns host telemetry routing and canonical
context/lab-log updates after integration.
