# Run the isolated host playground

Use this runbook to rehearse Git and Solana approval gates without hardware or personal configuration. All local state lives in a dedicated directory below `/tmp`; no existing repository is pushed by these examples. The [threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1) defines the security limits.

## Prerequisites

Use Linux with Git, bubblewrap, and the workspace's Rust toolchain. Install bubblewrap with `sudo apt install bubblewrap`, `sudo dnf install bubblewrap`, or `sudo pacman -S bubblewrap`. Kernel namespaces must be available. Offline verification also requires Python 3 and Node.js; dashboard JavaScript regressions use Node's built-in VM/assert modules with no npm packages. The dashboard server itself does not require Node.js.

Build the CLI using the locked, cached dependencies:

```bash
CARGO_NET_OFFLINE=true cargo build -p host-proxy --bin signet-proxy --locked
```

The three new direct dependencies are `ed25519-dalek` for Ed25519 signing, verification, and public-key decompression; `bs58` for Solana addresses/signatures; and `base64` for transaction encoding. Existing `sha2`, `k256`, `rand`, `rusqlite`, and `libc` cover the remaining work; no Solana SDK or HTTP/TLS dependency tree was added. Explicit devnet broadcast uses installed `curl` with its personal config disabled.

## Reset and inspect the sandbox

### Mission Control dashboard

Start the offline three-panel dashboard:

```bash
target/debug/signet-proxy serve --port 8787 --sim --playground /tmp/signet-playground
```

Open `http://127.0.0.1:8787`. Omitting `--sim` also selects the simulator. The server binds only to IPv4 loopback, embeds all HTML/CSS/JavaScript, and makes no CDN requests. Startup resets the dedicated marked playground, including its prior keys, commits and audit history. A lifetime lock excludes another gateway, server, or external reset; the dashboard's own reset keeps that lock across replacement. Finish or deny a pending review before resetting. An interrupted reset can be retried after restarting the server.

The five triggers exercise a real local x402 quote, a hostile raw payment intent, the immutable-commit Git gate, the offline Solana host signer, and real bubblewrap bypass probes. High-risk calls return `202` while review continues in a worker. Scroll each line, dial the displayed two-character hex code with Scroll and OK, then press OK again. DENY, STEER, and STOP feed the shared protocol friction state machine. STOP works while idle and during review; cancellation stays latched to the current prompt even if re-armed before commit. Re-arming permits a new prompt. Solana approval produces a verified offline transaction with a placeholder blockhash; it does not broadcast. The terminal runs every custom command inside bubblewrap, streams bounded output, and kills the process group after five seconds. There is no unsandboxed fallback.

The dashboard reads signed rows from `audit.db`, verifies the receipt signer pin and chain, and compares baseline/current bare `main` SHAs. Each tamper check exclusively creates a mode-`0600` copy in a fresh private `tamper-check-<random>/` directory, edits one decision byte, verifies rejection against the original signer, head and row count, then removes the directory. It never overwrites an existing `tampered_audit.db` alias and verifies the live database remains intact. Pipeline completion reflects the current action's receipt, command exit/timeout, or blocked bypass; the persistent last-receipt inspector does not determine unrelated actions' status. The discrepancy banner uses the structured payment amount and escalation reason, including a `$0.05` quote escalating at the quota boundary. The pipeline represents host-observed protocol progress; simulator telemetry does not prove execution on silicon.

USB mode accepts `--usb PATH` instead of `--sim`, with `--expected-pubkey HEX` to authorize actions against a trusted hardware signer. Without a pin, USB heartbeat telemetry is available but actions fail closed. Browser simulator inputs return `409` in USB mode. Review and input occur on the physical OLED, ALPS encoder, OK/DENY buttons and PC8 toggle; the host cannot observe live physical scrolling or dial position through v1 NDJSON. Idle and post-action heartbeats update armed state and spend. Reset clears disposable host state but cannot reset physical OWC spend. USB behavior for this dashboard remains unverified on silicon.

`GET /api/state` returns the current snapshot; `GET /events` sends named `state`, `pipeline`, `log`, and `tamper` SSE events plus heartbeat comments. Every snapshot has a unique per-server `server_id` and a revision increasing within that instance. The browser accepts only responses matching its current SSE instance and connection generation, then checks revision order; a reconnect invalidates pending POST responses, including responses from the same server. Playground reset preserves the server ID. Optional query parameters do not change route matching. Mutations require an exact localhost Host and, when present, an exact matching localhost Origin on the bound port. `POST /api/trigger/{x402-quote,hostile-lie,git-force-push,solana-transfer,direct-bypass}`, `/api/reset`, `/api/tamper-check`, and `/api/sandbox/exec` accept one active action at a time; concurrent actions return `409`. Simulator input is `POST /api/sim/input` with JSON `{"input":"PressDeny"}`, `{"input":"RotaryDelta","delta":1}`, or `{"input":"SetArmed","armed":false}`. Fast actions return a final `200` snapshot; longer actions return `202` with current state, and live events carry completion. HTTP requests have a three-second absolute read deadline and a 32 KiB total size limit; command stdout/stderr each have an 8 KiB cap. Slow SSE consumers are disconnected rather than blocking the signer. Payment prompt/receipt telemetry includes `amount_micro_usdc` and `escalation_reason`; the latter is null for USB because the unchanged v1 receipt does not carry that reason.

### Command-line sandbox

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
