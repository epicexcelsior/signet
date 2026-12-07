# Signet applications for CrossBar Dabao

## Isolated bring-up images

| Step | App | First observable signal |
|---|---|---|
| 2 | `oled-smoke` | The SSD1309 shows the animated SIGNET boot splash and then the SPI2 status screen with a wave at about 14 frames per second. |
| 3 | `buttons-piezo-smoke` | Press and release OK or DENY to see the button events. Hold OK for more than 800 ms to see `OK HOLD`. The piezo plays about 2 kHz on OK press and hold, and about 800 Hz on DENY press. |
| 4 | `encoder-switch-smoke` | Each encoder detent logs `CW pos=…` or `CCW pos=…`. The switch reports `ARMED` on low and `KILL_SWITCH` on high or open. |

Use the [Dabao pinout and bring-up order](../docs/HARDWARE_PINOUT.md#monday-bring-up). Steps 3 and 4 log events to Xous and to a configured USB-CDC connection. Each smoke image configures the pins for its own step. The Step 4 image loads the checked-in quadrature firmware onto BIO Core 0 and uses FIFO0 at a target sample rate of 20 kHz with 16 samples of debounce.

## Integrated image

- `signet-comms` handles USB-CDC, bounds NDJSON frames, and requires a version-matched ping within the past three seconds to forward a challenge.
- `signet-vault` evaluates policy, owns the signing key in application slot 140 and the spend counter at `APP_OWC_BEGIN`, and signs approved EIP-3009 authorizations. A counter read or commit fault disables signing until the next vault start.

| Vault feature | Behavior |
|---|---|
| Default | The vault is disarmed and returns unsigned `KILL_SWITCH` receipts. |
| `hw-oled` | Enables the SPI2 display for boot, idle status, physical review, and challenge results. |
| `hw-controls` | Enables the live stop switch, OK and DENY, piezo, and BIO encoder. Includes `hw-oled` and requires successful rendering for interactive approvals. The physical switch takes precedence over simulated arming. |
| `dev-sim-armed` | Enables simulated arming for bench T0 requests when hardware controls are disabled. |

The integrated vault requires a fresh three-second host heartbeat when accepting any challenge, bounds autonomous T0 signing by that heartbeat, and allows interactive T1–T3 human review up to `req.ttl_ms` while continuously polling the stop switch. T1 accepts an OK tap or hold. T2 requires reviewing every page and then holding OK. T3 requires reviewing every page, selecting each confirmation digit with the encoder and OK, and pressing OK again to submit. DENY ends a pending review.

The upstream Dabao `keystore` registers with unlimited connections and enables application key access. The Signet process split protects the vault's live memory. On this upstream build, any co-loaded process that can connect to `keystore` can also access the application slots, so load only trusted Xous processes. [Keystore registration](../_refs/xous-core/services/keystore/src/main.rs) · [Dabao features](../_refs/xous-core/services/keystore/Cargo.toml)

## Build in a clean `xous-core` checkout

Install the Xous target standard library for Rust 1.100.1. From the Signet root, copy these packages and adjust relative paths in the copies.

```bash
packages=(signet-ipc signet-comms signet-vault signet-oled oled-smoke buttons-piezo-smoke encoder-switch-smoke)
for package in "${packages[@]}"; do
  mkdir "_refs/xous-core/apps-dabao/$package"
  cp -R "dabao-app/$package/Cargo.toml" "dabao-app/$package/src" "_refs/xous-core/apps-dabao/$package/"
  sed -i 's|../../_refs/xous-core/|../../|g; s|../../crates/signet-proto|../../../../crates/signet-proto|g' \
    "_refs/xous-core/apps-dabao/$package/Cargo.toml"
done
sed -i 's|../../../bio/quad_encoder|../../../../../bio/quad_encoder|' \
  _refs/xous-core/apps-dabao/encoder-switch-smoke/src/controls.rs
cd _refs/xous-core
```

Add the packages to the existing `[workspace].members` array in `Cargo.toml`.

```toml
  "apps-dabao/signet-ipc",
  "apps-dabao/signet-comms",
  "apps-dabao/signet-vault",
  "apps-dabao/signet-oled",
  "apps-dabao/oled-smoke",
  "apps-dabao/buttons-piezo-smoke",
  "apps-dabao/encoder-switch-smoke",
```

Run the command for the image you want. Copy the generated UF2 files to a named directory before building a different image, since each build writes to the same output paths.

```bash
cargo +1.100.1 xtask dabao oled-smoke --no-timestamp
cargo +1.100.1 xtask dabao buttons-piezo-smoke --no-timestamp
cargo +1.100.1 xtask dabao encoder-switch-smoke --no-timestamp
cargo +1.100.1 xtask dabao signet-comms signet-vault --no-timestamp \
  --app-feature signet-vault/hw-oled --app-feature signet-vault/hw-controls
```

The UF2 files are in `target/riscv32imac-unknown-xous-elf/release/`. Keep `dabao-console` out of the integrated image because it competes with `signet-comms` for the upstream USB serial receive hook.

For the first flash, copy `loader.uf2`, `xous.uf2`, and `apps.uf2` to the `BAOCHIP` USB mass-storage volume. Run `sync` and cleanly unmount the volume before pressing `PROG`. [Upstream Dabao build and flash instructions](../_refs/xous-core/README-baochip.md)
