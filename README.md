# Signet

AI agents can push code, send messages and spend money. An injected instruction can fool a software prompt. **Signet puts approval on a $10-class CrossBar Dabao desk switch.** Turn the dial to review the exact action on the OLED. Hold OK, press DENY or flip STOP.

**On December 12, OpenCode pushed a real GitHub commit with Dabao’s approval.** Local Kev advised allow. Signet still required physical review. GitHub’s API independently confirmed the exact commit shown on the board. [GitHub change](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae) · [Demo](docs/DEMO.md) · [Bench evidence](docs/LAB_LOG.md#december-12-live-opencode-push)

OpenCode runs in a Linux sandbox without GitHub credentials. A trusted host gateway checks the board’s pinned signature and the exact action before writing to GitHub. Kev can raise the review tier. Only Dabao can sign the approval. [Trust boundaries](docs/THREAT_MODEL.md)

## Verify the recorded approval without a board

With Python 3 and the `pycryptodomex` and `ecdsa` packages installed in your Python environment, run this single offline command:

```bash
python3 -B scripts/verify_crypto_independent.py --opencode-receipt
```

It recomputes the Git action digest from the [public receipt](docs/evidence/opencode_github_receipt.json), checks the pinned T2 ALLOW signature, and proves that changing the commit invalidates approval. It needs no credentials, Rust build, device or network. The signature proves the recorded authorization; the linked GitHub commit and captured run supply the separate delivery and workflow evidence.

## Why Baochip-1x open silicon?

| Baochip feature | Signet’s use and evidence |
| --- | --- |
| BIO I/O Core 0 | Samples the physical dial at 20 kHz and sends detents to the review app. The separate RTL regression at 10 MHz sampling produced `+1, +1, -1` on unmodified ASIC RTL. [Encoder source and BIO-surfer waveform reproduction](bio/quad_encoder/README.md) · [Recorded simulation output](docs/evidence/bio_sim_proof.txt) |
| MMU and Xous | USB parsing and signing run in separate address spaces. The paired-image key/counter ACL is compiled and simulated; its distinct-caller silicon test remains open. [Boundary and limits](docs/THREAT_MODEL.md#trust-boundaries) |
| Keystore and RRAM one-way counter | Stores the receipt key on-chip and tracks automatic x402 fixture authorizations across reboots. Receipts use software secp256k1; Git approval uses no payment ticks. [Protocol](docs/PROTOCOL.md) · [Bench proof](docs/LAB_LOG.md) |
| Corigine USB driver | Signet’s local patch preserves the caller’s IRQ mask and pending events around CDC writes. The bench update restored complete OLED telemetry frames. Fresh USB opens passed 20/20 after idle with the host startup drain. [Patch, reproduction and results](scripts/patches/README.md) |

The RTL run emits `waveform/quad_encoder.fst`; open that file in BIO-surfer to inspect the encoder transitions and FIFO output.

## Quickstart: simulator in three commands

On Linux, install Git, Rust with Cargo, a C compiler/linker, and bubblewrap with user namespaces enabled. Use a browser for Mission Control. The first build downloads the locked dependencies.

```bash
git clone https://github.com/epicexcelsior/signet.git && cd signet
cargo build --release --locked -p host-proxy --bin signet-proxy
./scripts/signet-demo.sh --sim
```

Open `http://127.0.0.1:8787`. Request a Git push, turn the on-screen dial through the review and select **HOLD OK**. The simulator signs its own receipt and writes to a disposable local Git remote. **1-Byte Tamper Check** demonstrates rejection of an edited audit copy.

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

The video shows a live GitHub approval and a separate STOP against local Git. The earlier follow-up webhook was blocked by its missing configuration. [Physical rehearsal](docs/SANDBOX_GATEWAYS.md#check-physical-stop-over-usb) · [Evidence and remaining gates](docs/CONTEXT.md)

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
