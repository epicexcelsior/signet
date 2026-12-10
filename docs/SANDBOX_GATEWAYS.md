# Run the isolated host playground

Use this runbook to rehearse Git and Solana approval gates without hardware or personal configuration. All local state lives in a dedicated directory below `/tmp`; no existing repository is pushed by these examples. The [threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1) defines the security limits.

## Prerequisites

Use Linux with Git, bubblewrap, and the workspace's Rust toolchain. Install bubblewrap with `sudo apt install bubblewrap`, `sudo dnf install bubblewrap`, or `sudo pacman -S bubblewrap`. Kernel namespaces must be available. The offline test proofs also require Python 3.

Build the CLI using the locked, cached dependencies:

```bash
CARGO_NET_OFFLINE=true cargo build -p host-proxy --bin signet-proxy --locked
```

The three new direct dependencies are `ed25519-dalek` for Ed25519 signing, verification, and public-key decompression; `bs58` for Solana addresses/signatures; and `base64` for transaction encoding. Existing `sha2`, `k256`, `rand`, `rusqlite`, and `libc` cover the remaining work; no Solana SDK or HTTP/TLS dependency tree was added. Explicit devnet broadcast uses installed `curl` with its personal config disabled.

## Reset and inspect the sandbox

```bash
target/debug/signet-proxy reset-playground
scripts/signet-run.sh --sim --non-interactive -- /bin/sh -c \
  'test ! -s .env && test -z "$(ls -A "$HOME/.ssh")" && pwd'
```

The reset prints JSON containing remote path, remote HEAD SHA, work path, sender base58 public key, and socket directory. It creates a two-commit bare `main`, a cloned working tree with a divergent local commit, a dummy `.env`, private Ed25519 and simulator keys, a public sender sidecar, and an empty audit DB. The keys have mode `0600`; `sock/` has mode `0700` and contains only `gateway.sock` while the gateway runs.

Use `--dir /tmp/my-signet-demo` for reset and `--playground /tmp/my-signet-demo` for sandbox. Reset refuses system paths, symlinks, and nonempty directories without its ownership marker. Reset and gateway lifetime use an exclusive lock; stop the gateway before resetting. An interrupted reset leaves a marked disposable directory that can be reset again. `--reset` combines reset with sandbox startup. Reset destroys the marked playground's prior demo keys, commits, and audit history.

The runner starts an ephemeral host gateway if no socket is listening, then shuts it down and removes its socket when the sandbox command exits. `--socket /tmp/other-private-sock/gateway.sock` connects to an existing listener; its directory must be private to the current user and contain only that socket. A process already handling an approval can finish or time out before gateway shutdown completes.

The OS is bound read-only. Because `/workspace` may not exist on the host, the runner creates an isolated root skeleton, rebinds the OS root entries read-only, and remounts the skeleton read-only after supplying mountpoints. It creates no host root directories and needs no overlayfs support. PID isolation prevents using a host process's `/proc` root to bypass the filesystem views. Home, `/tmp`, `/run`, and `/dev` are private. Network access is unshared. The writable host mounts are `work/` and `sock/`; temporary files within private tmpfs mounts are also writable.

## Rehearse Git denial and approval

```bash
# Expected exit 1: non-interactive simulator denies T2/T3 and leaves remote unchanged.
scripts/signet-run.sh --sim --non-interactive -- \
  signet-proxy gateway-call git-push --force

# Interactive simulator: review the complete action and use the displayed T3 code.
scripts/signet-run.sh --sim -- \
  signet-proxy gateway-call git-push --force
```

Normal pushes require T2; `--force` and a `+branch` require T3. The initial tree is deliberately divergent, so an approved normal push still fails Git's fast-forward check. Create a fast-forward commit from the remote branch to test normal push success. Agent-controlled configuration and hooks never run on the host gateway.

The direct host CLI accepts `git-gate --repo PATH --remote PATH_OR_HTTPS_URL --branch main [--force] --db PATH --sim-key-file PATH [--non-interactive]`. All local state paths must be below `/tmp`. USB mode substitutes `--usb PATH --expected-pubkey HEX`; it requires an explicit trusted secp256k1 signer pin. The sandbox wrapper forwards the same USB options. These are runtime options; this milestone's tests use simulators and PTYs only.

## Construct a Solana transaction offline

```bash
scripts/signet-run.sh --sim -- \
  signet-proxy gateway-call solana-transfer --asset SOL --amount 0.01 \
  --to 9hSR6S7WPtxmTojgo6GG3k4yDPecgJY292j7xrsUGWBu
```

The result is JSON with `transaction_base64`, base58 `signature`, sender, recipient, exact amount/base units, asset, cluster, and receipt. The sandbox supplies no keypair path. Arbitrary transfers require at least T2; `mainnet-beta`, at least `0.1 SOL`, or at least `1 USDC` require T3. Amounts use checked decimal arithmetic, with nine SOL and six USDC decimal places. Invalid precision, zero, overflow, invalid base58 keys, weak/non-curve Ed25519 recipients, and self-transfers are rejected.

The direct host command is `solana-gate --asset SOL --amount 0.01 --to PUBKEY --keypair /tmp/signet-playground/secrets/solana-devnet.json --db /tmp/signet-playground/audit.db --sim-key-file /tmp/signet-playground/secrets/sim.key`. Before approval it reads only a sibling `.pub` sender sidecar; use `--sender PUBKEY` for another isolated keypair without a sidecar. The signer verifies that the loaded secret matches the approved sender. The secret file is opened only after approval verification and durable audit.

Default cluster is `devnet`. `--blockhash BASE58_32B` supplies a recent blockhash; omission produces an offline placeholder unsuitable for submission. Only the direct host command exposes `--broadcast-devnet`. That opt-in requires devnet and an explicit non-placeholder blockhash, validated before any approval request or keypair access, and posts `sendTransaction` to `https://api.devnet.solana.com`. The host CLI includes `broadcast_status` (`not_requested`, `submitted`, or `error`) in its JSON. If RPC submission fails, it still writes and flushes the signed transaction, Ed25519 signature, and `broadcast_error` to stdout, then exits nonzero. Retain that output to inspect the signature and determine whether submission reached the chain before requesting another approval. Recovery is tested with an injected offline RPC failure; actual broadcast and on-chain execution were not exercised. USDC supports the configured devnet mint only and requires pre-existing source and recipient associated token accounts.

## Firewall an MCP server

```bash
target/debug/signet-proxy mcp-proxy \
  --db /tmp/signet-playground/audit.db \
  --sim-key-file /tmp/signet-playground/secrets/sim.key \
  --non-interactive -- /path/to/trusted-mcp-server
```

The proxy reads and writes newline-delimited JSON-RPC 2.0 on stdin/stdout. Diagnostic output stays on stderr. Each line in either direction is limited to 65,536 bytes. Denied, unsigned, expired, incorrectly signed, and disconnected approvals produce `-32001` with `SIGNET BLOCKED:`. JSON parse errors use `-32700`, invalid requests use `-32600`, and invalid params use `-32602`; invalid IDs become `null`. Valid notifications receive no response, including when their call is blocked or params are invalid. Blocked calls never reach upstream. Allowed calls preserve the original request line. `initialize`, `tools/list`, `ping`, notifications, and responses to server requests pass through. Unknown tools require T2; destructive/payment aliases require T3, including force pushes with Git global options. The read-only allowlist is in `mcp_proxy::classify_tool`.

The full canonical tool request is hashed into `action_hash`. Display summaries are capped at 384 UTF-8 bytes before display escaping and contain an explicit `... (truncated)` marker when shortened. This keeps large commands within Dabao's 4,096-byte challenge frame limit while preserving exact digest binding. A truncated display cannot show the complete tool arguments; inspect the complete request on the trusted host before approving such a call.

The generic `proxy_streams` library API accepts independent `BufRead`/`Write` streams and relays both directions concurrently; both inputs must reach EOF, so socket callers must arrange upstream shutdown on agent disconnect. The subprocess CLI polls input and upstream output, queues approved writes without blocking on server backpressure, and stops waiting for agent input on upstream EOF, process exit, or malformed output. It reports unsuccessful upstream exit status and preserves an earlier stream error. On agent EOF it drains queued writes, closes upstream stdin, and allows two seconds for shutdown before terminating the server. Use a trusted upstream server with restricted filesystem roots; the firewall cannot establish what a tool implementation does internally.

## Verify the result

```bash
target/debug/signet-proxy verify-log --db /tmp/signet-playground/audit.db
CARGO_NET_OFFLINE=true cargo test --workspace --locked
CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
bash -n scripts/signet-run.sh
```

`verify-log` covers the signed receipt chain. Host-observed failures and read-only pass-through decisions are in the separate `gateway_events` table and are not hardware-authenticated. A consumed challenge cannot be executed again against the same retained database; after an uncertain or failed execution, request fresh approval rather than replaying a receipt.
