# Signet — Physical Approval Firewall for Sandboxed AI Agents

1. Run the agent in a Linux bubblewrap (`bwrap`) sandbox without the credentials for protected actions.
2. The agent requests a GitHub push, issue comment or closure, comms webhook send, or Solana Devnet transfer over a Unix socket. The trusted host gateway holds the credentials and performs approved actions.
3. Review the request on the CrossBar Dabao OLED. Use the rotary encoder and buttons to approve or deny. Flip the hardware STOP switch to block a pending request.
4. The gateway verifies Dabao's secp256k1 signature and records the receipt in a hash-chained audit log before executing an approved request. An unsigned STOP blocks execution and is recorded as a host observation.

**LIVE ON SILICON** covers signed x402 fixture decisions, physical STOP on a scratch Git push, and the December 10 `bwrap` CLI run with a GitHub push, issue read and comment, `ntfy.sh` delivery, and a finalized 0.001 SOL Devnet transfer. **COMPILED / SIMULATED** covers host builds and local approval and isolation tests. **PENDING ON SILICON** covers the browser-driven live integrations walkthrough, perfboard transfer, and Dabao-to-ESP32-C6 UART. [Current proof and next run](docs/CONTEXT.md)

## Live demo

Use Linux with Git, bubblewrap, curl, the Rust toolchain, and a wired Dabao running `signet --hw-all`. Put the demo credentials in the host's `~/.config/signet-live.env` with mode `0600`. Set `DABAO_SIGNER_PUBKEY` to the trusted Dabao secp256k1 public key before starting. [Live gateway setup](docs/SANDBOX_GATEWAYS.md#use-live-host-gateways)

Build the proxy. On builds that list `--live` in `signet-proxy serve --help`, start Mission Control and open the printed localhost URL.

```bash
cargo build --locked -p host-proxy
live_demo="$(mktemp -d /tmp/signet-demo.XXXXXX)"
target/debug/signet-proxy serve --live --usb /dev/ttyACM0 \
  --expected-pubkey "$DABAO_SIGNER_PUBKEY" --port 0 --playground "$live_demo"
```

For a terminal session, start the live sandbox with a fresh playground. The reset clones the configured nonempty disposable GitHub repository.

```bash
live_demo="$(mktemp -d /tmp/signet-demo.XXXXXX)"
./scripts/signet-run.sh --live --reset --playground "$live_demo" \
  --usb /dev/ttyACM0 --expected-pubkey "$DABAO_SIGNER_PUBKEY" -- /bin/sh
```

From the sandbox shell, use `signet-proxy gateway-call` to request an action against the disposable destination. Compare the resulting commit, issue, webhook delivery, or confirmed transaction with the pinned Dabao receipt. [Demo sequence](docs/SANDBOX_GATEWAYS.md#berlin-demo-sequence)

## Offline fallback

```bash
cargo build --locked -p host-proxy
offline_demo="$(mktemp -d /tmp/signet-demo-offline.XXXXXX)"
target/debug/signet-proxy serve --sim --port 0 --playground "$offline_demo"
```

Open the localhost URL. Request the 5¢ fixture quote, deny the $45 request, stop a scratch Git push, and run the audit tamper check. For the scripted simulator run use `./scripts/berlin_demo.sh --sim`. [Dashboard walkthrough](docs/SANDBOX_GATEWAYS.md#mission-control-dashboard)

## Docs map

| Guide | What it covers |
|---|---|
| [Current stage](docs/CONTEXT.md) | Verified behavior and the next physical proof |
| [Host gateways](docs/SANDBOX_GATEWAYS.md) | Live configuration, sandbox, demo, and verification |
| [Protocol](docs/PROTOCOL.md) | Request, policy, and receipt formats |
| [Threat model](docs/THREAT_MODEL.md) | Trust boundaries and security limits |
| [Hardware pinout](docs/HARDWARE_PINOUT.md) | Wiring and bench sequence |
| [Lab log](docs/LAB_LOG.md) | Commands and results |
| [Architecture decisions](docs/ADR.md) | Design decisions and tradeoffs |
| [Perfboard guide](docs/PERFBOARD_GUIDE.md) | Post-demo solder transfer |
| [Evidence](docs/evidence/) · [Deferred work](docs/deferred/) · [Archive](docs/archive/) | Raw proofs, backlog, and dated reports |

Run `./scripts/check_all.sh` for offline verification. Run `./scripts/handoff.sh` to refresh the local `HANDOFF.md`. [Verification prerequisites and commands](docs/SANDBOX_GATEWAYS.md#verify-the-result)
