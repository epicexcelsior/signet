# Signet

AI agents can push code, spend money and message the world. Software prompts on the same laptop can be tricked or bypassed. Signet moves approval onto a **$10 open-silicon CrossBar Dabao desk switch**. Review the action on the OLED, turn the dial, hold OK, press DENY or flip STOP.

The agent runs inside Linux bubblewrap without protected credentials. A trusted host gateway holds those credentials, verifies Dabao’s signed receipt, records it and performs the exact approved action. STOP blocks pending approvals. It cannot recall a released authorization. [Security boundary](docs/THREAT_MODEL.md)

**Live evidence** includes GitHub pushes and issue comments, ntfy messages and Solana Devnet transfers. Local Kev advice preceded a dashboard-triggered GitHub push. The complete OpenCode → Kev → Dabao → GitHub run and the new ACL/USB images await bench verification. [Evidence](docs/CONTEXT.md)

## Why Baochip-1x silicon

| Capability | What Signet uses it for |
|---|---|
| Xous MMU and keystore | Separate USB parsing from signing. In the verified image pair, only the vault can access key 140 and counter 129 through keystore. [ACL and assumptions](scripts/patches/README.md) |
| 700 MHz BIO fabric | Core 0 samples the dial at 20 kHz on hardware. [Verilator](docs/evidence/bio_sim_proof.txt) recorded +1, +1, −1 and emitted a waveform for BIO-surfer. [Reproduce](bio/quad_encoder/README.md) |
| RRAM one-way counters | Preserve authorized x402 spend across reboot. Epoch 2 uses slot 129 with a $5 autonomous ceiling. [Quota semantics](docs/CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules) |
| Corigine USB driver | Preserve pending USB interrupts during nested writes. Signet also prioritizes replies over OLED telemetry. [Upstream patch](scripts/patches/README.md) |

## Try it

On Linux, install Git, bubblewrap, curl and the repository’s Rust toolchain. Choose the simulator or the wired Dabao. Stop other serial readers before USB startup. The simulator signs its own receipts and uses disposable local state.

```bash
cargo build --release --locked -p host-proxy --bin signet-proxy
./scripts/signet-demo.sh --sim
# Or use USB with the recorded HMV91R pin
./scripts/signet-demo.sh --ui --usb /dev/ttyACM0
```

For a different board, set `SIGNET_EXPECTED_PUBKEY` to its independently verified signer key before starting USB. Open the printed localhost URL. For actual external actions, configure private host credentials and add `--live` to the USB command. Keep payment rehearsals in the simulator. [Setup and operator runbook](docs/SANDBOX_GATEWAYS.md)

## How to verify it’s not simulated

With USB and the disposable live GitHub repository configured, try these checks.

1. Request a Git push, press DENY and check that the remote commit is unchanged.
2. Repeat, review every page and hold OK. Independently compare GitHub’s commit with the signed receipt’s reviewed commit.
3. Flip STOP during a pending request. Confirm the lock, blocked result and unchanged remote. Re-arm only after observing the rejection.
4. Verify the pinned audit chain, then edit a disposable copy by one byte and confirm rejection. [Live verification commands](docs/SANDBOX_GATEWAYS.md#saturday-silicon-check)

[Current proof](docs/CONTEXT.md) · [Roadmap](docs/ROADMAP.md) · [Protocol](docs/PROTOCOL.md) · [Threat model](docs/THREAT_MODEL.md) · [Pinout](docs/HARDWARE_PINOUT.md) · [Perfboard](docs/PERFBOARD_GUIDE.md) · [Architecture decisions](docs/ADR.md) · [Lab log](docs/LAB_LOG.md) · [Secret audit](docs/SECRET_AUDIT.md)

Run `./scripts/check_all.sh` for offline verification. [Checks and prerequisites](docs/SANDBOX_GATEWAYS.md#verify-the-result)
