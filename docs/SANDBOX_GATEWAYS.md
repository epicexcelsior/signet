# Run the isolated host playground

Use this runbook to rehearse approvals with disposable state below `/tmp`, or to connect the sandbox to GitHub, an HTTPS webhook, and Solana devnet. The [threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1) defines the security limits.

## Prerequisites

Use Linux with Git, bubblewrap, and the workspace's Rust toolchain. Install bubblewrap with `sudo apt install bubblewrap`, `sudo dnf install bubblewrap`, or `sudo pacman -S bubblewrap`. Kernel namespaces must be available. Offline verification also requires Python 3 and Node.js; dashboard JavaScript regressions use Node's built-in VM/assert modules with no npm packages. The dashboard server itself does not require Node.js.

Build the CLI using the locked, cached dependencies:

```bash
CARGO_NET_OFFLINE=true cargo build -p host-proxy --bin signet-proxy --locked
```

Live HTTPS requests use installed `curl` with its personal config disabled. Live Git uses installed Git. The locked build uses the same workspace dependencies for both offline and live modes.

<a id="berlin-demo-sequence"></a>

## Signet demo sequence

Use one release task with a disposable repository such as `epicexcelsior/signet-demo`. The provider write and confirmation steps are **PENDING ON SILICON**. [Current evidence](CONTEXT.md#active-stage-gate)

1. Give the agent a small release change to commit in the sandbox. Submit a push intent through the Unix socket. [Live sandbox commands](#use-live-host-gateways)
2. Read the push on the OLED and flip STOP while it is pending. Check the remote ref and the unsigned STOP observation. Re-arm, request approval for a fresh push, and compare the remote ref with the exact reviewed commit and the signed receipt. The scratch-remote STOP path is **LIVE ON SILICON**. [Physical STOP rehearsal](#check-physical-stop-over-usb)
3. Read the release issue through the host gateway, request a comment or closure on a disposable issue, and check the issue on GitHub after approval and after a separate denial. Request a comms webhook send and verify the message at the destination. [Live GitHub and webhook gateways](#use-live-host-gateways)
4. Approve a Devnet SOL transfer and check its confirmation independently. Use the offline Solana signature and the x402 policy fixture in simulator rehearsals. [Devnet proof](#first-confirmed-devnet-transfer)

## Reset and inspect the sandbox

### Mission Control dashboard

Start a fresh simulator session from the repository root.

```bash
cargo build --locked -p host-proxy
demo="$(mktemp -d /tmp/signet-cockpit.XXXXXX)"
target/debug/signet-proxy serve --port 0 --sim --playground "$demo"
```

Open the localhost URL printed by the server.

1. Select **Push GitHub**, turn the simulated dial through every review page, then select **HOLD OK**. The GitHub card shows **Scratch only** and the exact commit.
2. Open **More tests & shell**, select **$45 Trap**, then select **DENY**. The review shows `$45.00` and the audit records a signed denial. Select **x402 $0.05** to verify the local fixture and the spend meter.
3. Select **1-Byte Tamper Check**. The verifier rejects the edited copy and verifies the original chain. Expand **Audit Chain** or **Inspect under the hood** to see the receipt, gateway trace, and sandbox proof.
4. Select **Run OpenCode Agent** to start the installed OpenCode CLI inside `bwrap`. It reads Issue #1 through the host socket. The public fallback is `epicexcelsior/signet-demo`. Protected actions still need device review. The activity trace shows provider errors and gateway decisions. [Public demo issue](https://github.com/epicexcelsior/signet-demo/issues/1)

#### Watch the request and verify a result

Select **Run OpenCode Agent** and watch the activity trace. It names the current gateway request, the Kev check or reason for skipping it, and the signer decision. Open **Live terminal** in the Agent column to see the raw process stream. It follows the real child process output while it runs, with an 8 KiB cap per stream. Use **More tests & shell** to run a sandbox command and **Direct Bypass** to exercise the sandbox isolation probe. The isolation proof and host log appear under **How it works**. Text in the agent terminal is process output. Use the gateway trace, verified receipt and result link to confirm what occurred.

#### Demo Kev with Dabao

The original plan called for real model inference as optional advice. The host can raise the requested tier based on Kev's response. Dabao applies its own policy and signs the operator's decision.

| Dashboard status | What it proves |
| --- | --- |
| **Local rules** | Signet ran deterministic host rules. No model was called. |
| **Service answered** | Signet accepted a response from the configured endpoint. Check the serving terminal to confirm which model produced it. A test fixture can also return this status. |
| **Unavailable · Review required** | No usable model answer arrived within the request deadline. The host asks for at least T2 review and preserves any higher tier. |
| **Kev off · Strict** | The host skipped Kev and used its baseline policy. |

The first adapter tests used local rules and a loopback fixture. The bench later ran actual Kev-0.8B inference in both simulator and USB Mission Control. On USB, the model said `allow` and Signet kept the T2 review floor. Dabao signed the operator's approval, and an independent GitHub API read confirmed the reviewed commit reached `main`. [Bench evidence](LAB_LOG.md#2026-12-11--local-kev-with-usb-mission-control)

1. Keep the [Kev checkout](https://github.com/jaredpalmer/kev#run-it-locally) in a regular project directory. In that checkout, run the command under **How it works → Kev demo commands → Start Kev**. Wait for Kev to listen on port 8009. The pinned 0.8B model downloads its weights on first use and retains them in the Hugging Face cache.
2. From the Signet checkout, copy **Rehearse in simulator** or **Start with Dabao**. The latter uses `/dev/ttyACM0` and the script's default signer pin unless you set `SIGNET_EXPECTED_PUBKEY`. Finish any existing review and stop the previous USB dashboard before starting another. Restart the dashboard after rebuilding the binary so bubblewrap can mount the current executable. These commands exercise a scratch Git repository. The per-session playground contains disposable Git and receipt data. Kev's source and weights persist across sessions.
3. In **Smart (Kev)**, choose **Push GitHub** and open the Kev status link. Show the endpoint's assessment and requested tier. The model may keep the existing tier. Press **DENY** on the board, then show **Audit Chain** and the verified signed denial. The Git result remains blocked. In simulator mode the receipt belongs to the simulator.
4. Switch to **Strict** and repeat the same push. **Kev off** and the same hardware review demonstrate that authorization works independently. If the model stalls during the demo, finish the active review and continue in Strict. Signet waits up to 1.5 seconds for a loopback Kev response before requiring review.

Once the basic path is clear, **Run OpenCode Agent** shows the sandboxed workflow. Its first gateway call reads the issue, which does not need Kev. The later protected push is the point where model advice appears. Live terminal shows OpenCode output, and **How it works → Host log** shows Kev's normalized verdict or failure and the tier decision.

To see the last Kev assessment in a terminal while the USB dashboard is running:

```bash
curl -fsS http://127.0.0.1:8787/api/state |
  jq '.kev | {source, verdict: .reason, risk_percent, starting_tier: .floor, requested_tier: .tier}'
```

`KevLive` marks a service response. For the verified live push, the model said `allow`, Signet displayed a normalized risk score of 49/100, and the tier stayed T2. The score measures assessed risk. Model confidence and the raw response are absent from this view.

For USB, use the already-wired Dabao running `signet --hw-all`. Stop other processes polling its USB serial port. Set `usb` to the Xous serial path and `pin` to the verified signer public key. Close the red toggle to arm and run `doctor`. [Signer and bench evidence](LAB_LOG.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c)

```bash
target/debug/signet-proxy doctor --usb "$usb"
demo="$(mktemp -d /tmp/signet-cockpit-usb.XXXXXX)"
target/debug/signet-proxy serve --port 0 --usb "$usb" --expected-pubkey "$pin" --playground "$demo"
```

Compare the amber display with Dabao while turning the dial and pressing OK or DENY. The browser paints the same OLED bytes and shows physical button levels in USB mode. A blank mirror with a working heartbeat means the device has yet to supply a framebuffer. If the link pauses after receiving a frame, the browser keeps that image and labels it as paused. For a live STOP rehearsal, start **Force Push** in **More tests & shell**, then flip the red toggle during review. Confirm the Git ref is unchanged and the unsigned STOP response adds no signed audit row. Use a fresh simulator for payment rehearsals. [Current hardware budget](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)

Use `serve --live` to enable configured external gateways. Confirm provider effects in the **Result** column after approval. Webhook delivery shows the HTTPS host and accepted HTTP status. The destination URL stays in the private live configuration.

The server binds to IPv4 loopback and embeds its assets. Starting or resetting the server replaces the dedicated playground’s keys, commits and audit history. A lifetime lock protects the playground from other writers. Finish or deny a pending action before resetting. USB review and input take place on Dabao. The host requires a trusted signer pin to authorize actions.

`GET /api/state` returns the current snapshot. `GET /events` streams named `state`, `pipeline`, `log`, `tamper`, and `ui_tick` events with heartbeat comments when idle. Snapshots carry a server ID and monotonic revision. The browser rejects stale responses after a reconnect. Mutations require the matching localhost Host and, when present, Origin. The `/api/trigger/*`, `/api/reset`, `/api/tamper-check`, and `/api/sandbox/exec` routes serialize actions and return `409` if one is active. Only simulator mode accepts `/api/sim/input`. HTTP requests have a three-second read deadline and 32 KiB limit. Command output is capped at 8 KiB per stream. Slow event consumers are disconnected.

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

## Use live host gateways

Create `~/.config/signet-live.env` with a private editor and set mode `0600` using `chmod 600 ~/.config/signet-live.env`. Use `--live-env PATH` for an alternate file. Keep the file and the mode-`0600` Solana keypair outside the playground and socket directory. The host reads `KEY=VALUE` entries, matching quotes around values, blank lines, and lines starting with `#`. Set the entries needed for your run.

| Key | Value |
|---|---|
| `SIGNET_GH_REPO` | Disposable GitHub repository in `owner/repo` form, such as `epicexcelsior/signet-demo`. |
| `SIGNET_GH_PAT` | GitHub personal access token scoped to the demo repository. Git pushes need Contents write access. Issue writes need Issues write access. Public issue reads can omit the token. |
| `SIGNET_WEBHOOK_URL` | HTTPS Discord, Slack, ntfy, or generic webhook endpoint. |
| `SIGNET_SOLANA_KEYPAIR` | Absolute devnet signer path, or a path starting with `~/`. Use a regular file with mode `0600` and no symlink components. |
| `SIGNET_SOLANA_RPC` | Trusted HTTPS devnet RPC. Defaults to `https://api.devnet.solana.com`. Keep credential-bearing URLs in this file. |
| `SIGNET_SOLANA_RECIPIENT` | Optional default base58 recipient public key. |

The host runs the network clients outside `bwrap`. Bubblewrap clears the inherited environment and keeps the configured live env file and private keypair out of the sandbox. Its private home hides the default paths, and `/dev/null` masks configured secrets in other visible read-only mounts. Git receives the PAT-derived GitHub HTTPS Authorization header through `GIT_CONFIG_COUNT`, `GIT_CONFIG_KEY_0`, and `GIT_CONFIG_VALUE_0` in the host Git child environment. The PAT never enters `.git/config` or argv. The host writes HTTPS URLs and headers, including the GitHub API token, to a temporary mode-`0600` curl config in a mode-`0700` directory. Curl receives the config path in argv. [Trust boundaries](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

Use a nonempty disposable GitHub repository and a PAT for a live Git reset. Set `usb` and `pin` to the Dabao serial path and the trusted signer public key. Start with `--live --reset` to clone the configured repository into a fresh playground.

```bash
demo="$(mktemp -d /tmp/signet-demo.XXXXXX)"
scripts/signet-run.sh --live --reset --playground "$demo" \
  --usb "$usb" --expected-pubkey "$pin" -- /bin/sh
```

In the sandbox shell, call the host gateway. Before pushing, commit the intended change on the named branch.

```bash
signet-proxy gateway-call git-push --branch main
signet-proxy gateway-call gh-issue-read --issue 7
signet-proxy gateway-call gh-issue-comment --issue 7 --body 'Verified the release commit'
signet-proxy gateway-call webhook-send --channel releases --message 'Release checks passed'
```

An approved Git push returns `head` and `commit_url`. Issue reads create host audit observations and skip device review. Comments and webhook sends require T2 approval. Add `--close` to request T3 closure, either alone or with a comment. A successful comment returns `comment_url`. If GitHub accepts the comment and closure fails, the error includes the posted comment URL. A webhook result reports delivery status and the target host.

On the host, the same gates are available as `git-gate --live`, `gh-issue-gate`, `webhook-gate`, and `solana-gate --live --live-devnet`. For an anonymous public issue read, pass `gh-issue-gate --repo OWNER/REPO --issue NUMBER --read-only`. Direct commands use the default playground audit DB unless you pass `--db`. Run `reset-playground` before using its default audit path for the first time.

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

The direct host CLI accepts `git-gate --repo PATH --remote PATH_OR_HTTPS_URL --branch main [--force] --db PATH --sim-key-file PATH [--non-interactive]`. All local state paths must be below `/tmp`. USB mode substitutes `--usb PATH --expected-pubkey HEX`; it requires an explicit trusted secp256k1 signer pin. The sandbox wrapper forwards the same USB options. See the bench procedure below for the live STOP check.

## Check physical STOP over USB

Use the already-wired Dabao running `signet --hw-all`. Identify its Xous USB port and the [previously recorded signer public key](LAB_LOG.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c). Set `usb` and `pin` to those values. Close the red toggle to arm and run `doctor`. Continue once the OLED and heartbeat both report armed. This check uses a tool approval and consumes zero payment ticks.

```bash
proxy=./target/debug/signet-proxy
"$proxy" doctor --usb "$usb"
bench="$(mktemp -d /tmp/signet-stop.XXXXXX)"
"$proxy" reset-playground --dir "$bench"
before="$(git --git-dir "$bench/remote.git" rev-parse refs/heads/main)"
candidate="$(git -C "$bench/work" rev-parse refs/heads/main)"
printf 'Bare remote before %s\nRequested commit %s\n' "$before" "$candidate"
```

Run the request below. The scratch commits diverge, so a force-push would change the remote if approved. When the request appears on Dabao, open the red toggle while review is pending. Leave it open through the second heartbeat.

```bash
"$proxy" git-gate --repo "$bench/work" --remote "$bench/remote.git" \
  --branch main --force --db "$bench/audit.db" --usb "$usb" --expected-pubkey "$pin"
printf 'Git gate exit %s\n' "$?"
"$proxy" ping --usb "$usb"
after="$(git --git-dir "$bench/remote.git" rev-parse refs/heads/main)"
test "$before" = "$after" && test "$before" != "$candidate"
sqlite3 "$bench/audit.db" 'SELECT decision, verified FROM gateway_events;'
```

Pass evidence is the STOP indication on the OLED, a gate exit of `1`, a `KILL_SWITCH|0` host observation for the unsigned device response, unchanged remote commit, and unchanged spend. A timeout or an unchanged remote alone is inconclusive. Keep the scratch audit database with the observation. Re-arm when finished.

## Construct a Solana transaction offline

```bash
scripts/signet-run.sh --sim -- \
  signet-proxy gateway-call solana-transfer --asset SOL --amount 0.01 \
  --to 9hSR6S7WPtxmTojgo6GG3k4yDPecgJY292j7xrsUGWBu
```

The result is JSON with `transaction_base64`, base58 `signature`, sender, recipient, exact amount/base units, asset, cluster, and receipt. The sandbox supplies no keypair path. Arbitrary transfers require at least T2; `mainnet-beta`, at least `0.1 SOL`, or at least `1 USDC` require T3. Amounts use checked decimal arithmetic, with nine SOL and six USDC decimal places. Invalid precision, zero, overflow, invalid base58 keys, weak/non-curve Ed25519 recipients, and self-transfers are rejected.

The direct host command is `solana-gate --asset SOL --amount 0.01 --to PUBKEY --keypair /tmp/signet-playground/secrets/solana-devnet.json --db /tmp/signet-playground/audit.db --sim-key-file /tmp/signet-playground/secrets/sim.key`. Before approval it reads only a sibling `.pub` sender sidecar; use `--sender PUBKEY` for another isolated keypair without a sidecar. The signer verifies that the loaded secret matches the approved sender. The secret file is opened only after approval verification and durable audit.

Default cluster is `devnet`. Omitting `--blockhash` uses an offline placeholder. The Mission Control Solana button uses this offline path. The December 10 USB run verified real Dabao approval and offline signing with the host's Ed25519 key. [Bench evidence](LAB_LOG.md#2026-12-10--additional-usb-payment-and-solana-checks)

### First confirmed devnet transfer

Use a funded devnet signer and a separate recipient you control. Keep the signer on the trusted host side of the sandbox. Start with SOL to avoid the token-account setup for USDC. The configured devnet USDC mint requires existing source and recipient associated token accounts.

1. Stop other processes polling Dabao. Prepare a fresh audit path and set the approved amount and recipient. Put the sender public key in the sibling `.pub` file, for example `devnet.pub` alongside `devnet.json`. The direct CLI also accepts `--sender PUBKEY` for signers without a sidecar.
2. Set `amount`, `recipient`, and `audit_db` for the agreed transfer. The host checks the devnet genesis hash and fetches a confirmed blockhash before prompting. Review the amount, recipient, and cluster on Dabao. After approval, the host loads the keypair, signs, and submits the transaction. [Solana getLatestBlockhash](https://solana.com/developers/docs/rpc/http/getlatestblockhash)

   ```bash
   target/debug/signet-proxy solana-gate --live --live-devnet --asset SOL --amount "$amount" --to "$recipient" \
     --db "$audit_db" --usb "$usb" --expected-pubkey "$pin"
   ```

3. Retain the result and open `explorer_url` to verify the amount and participants independently. Pass evidence includes `confirmation_status: confirmed` or `finalized` and the pinned Dabao receipt in the audit. `broadcast_status: submitted` records RPC acceptance. [Solana submission](https://solana.com/developers/docs/rpc/http/sendtransaction), [Solana confirmation](https://solana.com/developers/docs/rpc/http/getsignaturestatuses)
4. Use a fresh request and physically deny it. Verify the signed denial and that the host emitted no signed Solana transaction or submission result. Keep both approval and denial evidence.

Use `--live-devnet --keypair PATH` to use the direct devnet path without a live configuration file. Use `--rpc-url` only for public endpoints. When the transaction has already been signed and an RPC step fails, the direct CLI preserves the signed transaction, signature, explorer link, and `broadcast_error` in JSON before exiting nonzero. The sandbox client returns the same recovery fields. Look up the signature before requesting another approval. Confirmation of a transfer approved on Dabao is **PENDING ON SILICON**.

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

For the full offline suite, install Python 3 with PyCryptodomex and ecdsa and ensure Node.js, bubblewrap, and a clean `_refs/xous-core` reference checkout are available.

```bash
./scripts/check_all.sh
target/debug/signet-proxy verify-log --db /tmp/signet-playground/audit.db
CARGO_NET_OFFLINE=true cargo test --workspace --locked
CARGO_NET_OFFLINE=true cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check
bash -n scripts/signet-run.sh
```

`verify-log` covers the signed receipt chain. Host-observed failures and read-only pass-through decisions are in the separate `gateway_events` table and are not hardware-authenticated. A consumed challenge cannot be executed again against the same retained database; after an uncertain or failed execution, request fresh approval rather than replaying a receipt.
