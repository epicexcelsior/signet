# Signet Dabao Detached Xous Application (`dabao-app/`)

Signet runs as two MMU-isolated Xous processes on CrossBar Dabao.

## Process Split (ADR-001)

- `signet-comms` handles USB-CDC, bounds NDJSON frames, and requires a version-matched ping within the past three seconds to forward a challenge.
- `signet-vault` evaluates policy, owns the signing key in application slot 140 and the spend counter at `APP_OWC_BEGIN`, and signs approved EIP-3009 authorizations. A counter read or commit fault disables signing until the next vault start. The unwired stop switch defaults to disarmed and produces unsigned `KILL_SWITCH` receipts.

The upstream Dabao `keystore` registers with unlimited connections and enables application key access. The Signet process split protects the vault's live memory. On this upstream build, any co-loaded process that can connect to `keystore` can also access the application slots, so load only trusted Xous processes. [Keystore registration](../_refs/xous-core/services/keystore/src/main.rs) · [Dabao features](../_refs/xous-core/services/keystore/Cargo.toml)

## Building Inside `xous-core`

Install the Xous target standard library for Rust 1.100.1. From the Signet root, copy the three packages into the reference workspace and adjust the dependency paths in those copies.

```bash
cp -R dabao-app/signet-{ipc,comms,vault} _refs/xous-core/apps-dabao/
cd _refs/xous-core
sed -i 's|../../_refs/xous-core/|../../|g; s|../../crates/signet-proto|../../../../crates/signet-proto|g' \
  apps-dabao/signet-{comms,vault}/Cargo.toml
```

Add these three entries to the existing `[workspace].members` array in `_refs/xous-core/Cargo.toml`.

```toml
  "apps-dabao/signet-ipc",
  "apps-dabao/signet-comms",
  "apps-dabao/signet-vault",
```

From `_refs/xous-core`, build the detached Signet applications together.

```bash
cargo +1.100.1 xtask dabao signet-comms signet-vault --no-timestamp
```

Keep `dabao-console` out of this image because it competes with `signet-comms` for the upstream USB serial receive hook. For a pre-wiring T0 bench test, add `--app-feature signet-vault/dev-sim-armed` to opt in to simulated arming. T1–T3 requests still require the physical controls.

For the first flash, copy `loader.uf2`, `xous.uf2`, and `apps.uf2` from the generated target release directory to the `BAOCHIP` USB mass-storage volume. Run `sync` and cleanly unmount the volume before pressing `PROG`. [Upstream Dabao build and flash instructions](../_refs/xous-core/README-baochip.md)
