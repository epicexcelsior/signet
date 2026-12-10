# Signet

Signet gives a person a physical approve, deny, and stop control for consequential actions requested by an agent. The CrossBar Dabao shows the request on its own screen. For an eligible small payment, it can sign automatically within a budget stored on the device.

## Try the demo

Use the wired Dabao to stop a pending Git push to a scratch remote. Verify that the remote commit stayed put, then open the audit evidence. The same dashboard also shows payment policy against a local fixture. [Berlin walkthrough](docs/SANDBOX_GATEWAYS.md#berlin-demo-sequence)

To run the offline checks from the terminal, use Cargo, Git and Python 3 with the Rust dependencies cached.

```bash
./scripts/berlin_demo.sh --sim
```

The script creates a fresh scratch directory for each run and prints the path to its audit database.

Look for three outcomes:

1. The demo's Claude hook request to force-push returns a denial. The scratch Git remote keeps its original commit.
2. The allowlisted 5¢ quote receives a signed authorization. The untrusted $45 request is escalated to physical review and denied by the scripted simulator.
3. Three signed receipts verify. Changing one byte in a copy of the audit database causes verification to fail.

The payment service is a local fixture. It accepts a signed authorization in the demo. A real USD Coin transfer requires an enrolled payer and settlement on the network. The December 9 Dabao run repeated these outcomes over USB-C and advanced the hardware spend counter by 5 ticks. A December 10 USB test confirmed that the red STOP switch cancels a pending Git approval. [Bench evidence and current next step](docs/CONTEXT.md)

## Verify or work on Signet

- Run `./scripts/check_all.sh` for the offline host and simulator suite. It expects Python 3 with PyCryptodome and ecdsa, Node.js, Linux bubblewrap, and the local Xous reference checkout. The command includes an independent signature verifier and a fresh simulator run. [Lab evidence](docs/LAB_LOG.md)
- Try the local Mission Control dashboard, Linux sandbox, and gated Git or Solana actions. [Host runbook](docs/SANDBOX_GATEWAYS.md)
- Review the request and receipt formats and the limits of host, device and audit trust. [Wire protocol](docs/PROTOCOL.md), [Threat model](docs/THREAT_MODEL.md)
- Wire or build for Dabao. [Pinout and bench sequence](docs/HARDWARE_PINOUT.md#monday-bring-up), [Xous firmware](dabao-app/README.md), [BIO encoder simulation](bio/quad_encoder/README.md)
- Reproduce the separate ESP32-C6 BLE loopback. [Bridge instructions](esp32c6-bridge/README.md)
- Run `./scripts/handoff.sh` to refresh a local, copyable `HANDOFF.md` before switching sessions. [Current scope and evidence](docs/CONTEXT.md)
