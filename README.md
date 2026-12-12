# Signet

**Signet keeps protected credentials outside the AI agent’s sandbox and puts higher-risk writes behind a CrossBar Dabao.** For a T2 Git push, turn the dial through every OLED page and hold OK. Review shows the repository, branch and exact commit. Press DENY to reject the request or flip STOP to cancel a pending review.

<img src="docs/hardware_photos/review.jpg" width="500" alt="Wired Dabao prototype with its OLED on T2 review page 5 of 5, showing Hold OK or Deny">

*December 11 camera still. Page 5 of 5 from a separate dashboard-triggered review. [December 11 GitHub commit](https://github.com/epicexcelsior/signet-demo/commit/aa0bf3c9c383e2958914e40ec55812ea5d1b1722)*

On December 12 (CET), sandboxed OpenCode read Issue #1, prepared a commit and requested a push. Kev, a local risk assessment model, advised allow. Signet retained T2 review and Dabao signed ALLOW. The trusted gateway verified the board’s pinned key and pushed the exact commit that GitHub’s API then confirmed. [GitHub commit](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae) · [Demo](docs/DEMO.md) · [Bench evidence](docs/LAB_LOG.md#december-12-live-opencode-push)

The gateway also protects issue writes, webhook sends and transfers. Kev can raise the review tier. [Trust boundaries](docs/THREAT_MODEL.md)

## Verify the recorded approval without a board

Run this command from the source directory with `uv` installed.

```bash
uv run --script scripts/verify_crypto_independent.py --opencode-receipt
```

The verifier checks the pinned T2 ALLOW and the Git action digest for `5bc8aebf7274a38911f44124d1f818fb3616d2ae`. Change its first character from `5` to `0` and the same signature fails verification with exit `1`. [Public receipt](docs/evidence/opencode_github_receipt.json) · [Verifier source](scripts/verify_crypto_independent.py)

```bash
uv run --script scripts/verify_crypto_independent.py --opencode-receipt \
  --try-commit 0bc8aebf7274a38911f44124d1f818fb3616d2ae
```

The first uncached run fetches the pinned Python packages. For offline verification, add `--offline` after `uv run` once cached, or run `python3 -B scripts/verify_crypto_independent.py --opencode-receipt` with `pycryptodomex` and `ecdsa` installed. The signed digest binds the remote, branch, force flag and commit. The [demo evidence](docs/DEMO.md) covers the separate review and GitHub observations.

## Why Baochip-1x open silicon?

| Baochip feature | Signet’s use and evidence |
| --- | --- |
| BIO I/O Core 0 | Samples the physical dial at 20 kHz and sends detents to the review app. At 10 MHz on the published ASIC RTL, four-sample debounce waits for a stable edge where the one-sample control writes early. The regression decodes `+1, +1, -1` in both runs. [Recorded waveform](bio/quad_encoder/quad_encoder.svg) · [Reproduce the RTL run](bio/quad_encoder/README.md#reproducing-build--rtl-simulation) · [Earlier simulation log](docs/evidence/bio_sim_proof.txt) |
| MMU and Xous | USB parsing and signing run in separate address spaces on the board. The additional key and counter access-control patch has passed compiled and simulated checks. Its distinct-caller test remains pending on silicon. [Boundary and limits](docs/THREAT_MODEL.md#trust-boundaries) |
| Keystore and RRAM one-way counter | Stores the receipt key on-chip and tracks automatic x402 fixture authorizations across reboots. Receipts use software secp256k1; Git approval uses no payment ticks. [Protocol](docs/PROTOCOL.md) · [Bench proof](docs/LAB_LOG.md) |
| Corigine USB driver | Signet’s local patch preserves the caller’s IRQ mask and pending events around CDC writes. The bench update restored complete OLED telemetry frames. Fresh USB opens passed 20/20 after idle with the host startup drain. [Patch, reproduction and results](scripts/patches/README.md) |

## Quickstart with the simulator

On Linux, install Git, Rust with Cargo, a C compiler/linker, and bubblewrap with user namespaces enabled. Open a terminal in the top-level directory of the extracted source archive or your clone of the repository. The first build downloads the locked dependencies. [Signet repository](https://github.com/epicexcelsior/signet)

```bash
cargo build --release --locked -p host-proxy --bin signet-proxy
./scripts/signet-demo.sh --sim
```

Open `http://127.0.0.1:8787` and select **Push GitHub**. Click the clockwise arrow beside the dial until the OLED shows the last review page, then select **HOLD OK**. The simulator signs its own receipt and updates the `signet-demo` branch of a disposable local Git remote. Select **1-Byte Tamper Check** to see `Tamper rejected · original intact`.

If port 8787 is busy, start the simulator on a free port and open the printed URL. [Free-port command](docs/SANDBOX_GATEWAYS.md#mission-control-dashboard)

If port 8787 is in use, assign a free port and open the URL printed by the server.

```bash
demo="$(mktemp -d /tmp/signet-cockpit.XXXXXX)"
target/release/signet-proxy serve --port 0 --sim --playground "$demo"
```

### Use a physical Dabao

With the [wired board](docs/HARDWARE_PINOUT.md) running `signet --hw-all`, close other serial readers and run:

```bash
./scripts/signet-demo.sh --ui --usb /dev/ttyACM0
```

The launcher defaults to the recorded HMV91R signer pin. A different board needs its independently verified public key passed with `--expected-pubkey HEX`. This command uses physical review with disposable local Git state. For OpenCode, Kev and a live disposable GitHub repository, follow the [operator runbook](docs/SANDBOX_GATEWAYS.md#prove-one-agent-push).

### Four physical verification checks

Use a disposable repository and a fresh candidate commit for each write check. Keep its starting ref for comparison.

1. **Deny:** request a Git push and press DENY. Verify the pinned signed rejection and unchanged remote ref.
2. **Approve:** request a fresh commit, turn the physical dial through every OLED page and hold OK for T2. Verify the pinned signed ALLOW and independently check that the remote contains the exact reviewed commit.
3. **Stop:** request a different commit and flip STOP while review is pending. Confirm the lock, blocked request and unchanged ref. STOP is an unsigned host observation and cannot undo an already released approval.
4. **Tamper:** verify the pinned audit chain and retained checkpoint, then change one byte in a disposable copy. The altered copy must fail verification while the original still passes. [Verification commands](docs/SANDBOX_GATEWAYS.md#saturday-silicon-check)

[Physical STOP rehearsal](docs/SANDBOX_GATEWAYS.md#check-physical-stop-over-usb) · [Evidence and remaining gates](docs/CONTEXT.md)

## Firmware and full offline checks

The host simulator needs only this repository. Firmware and the full suite also need the pinned Xous checkout:

```bash
mkdir -p _refs
git clone https://github.com/betrusted-io/xous-core.git _refs/xous-core
git -C _refs/xous-core checkout --detach 96ea02190b47568068e36793f96078f8274b035a
```

For firmware, install Rust `1.100.1` and its Xous toolkit with `cargo +1.100.1 xtask install-toolkit` from `_refs/xous-core`. From the Signet root, run `./scripts/flash_dabao.sh signet --hw-all --build-only` with Python 3 and `flock` available. Follow the [firmware instructions](dabao-app/README.md#build-in-a-clean-xous-core-checkout) to flash matched images.

For the full offline suite, install Python 3 with **`pycryptodomex` and `ecdsa`**, Node.js, `rustfmt` and `clippy`. Fetch Cargo dependencies once with `cargo fetch --locked`, then run **`./scripts/check_all.sh`**. It checks workspace tests, lint, formatting, independent cryptography, simulator behavior and HAL startup barriers. The [BIO RTL regression](bio/quad_encoder/README.md#reproducing-build--rtl-simulation) is a separate check.

[Current status](docs/CONTEXT.md) · [Roadmap](docs/ROADMAP.md) · [Protocol](docs/PROTOCOL.md) · [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) for Signet code
