# Run the isolated host playground

Use this runbook to rehearse approvals with disposable state below `/tmp`, or to connect the sandbox to GitHub, an HTTPS webhook, and Solana devnet. The [threat model](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1) defines the security limits.

## Prerequisites

Use Linux with Git, bubblewrap, and the workspace's Rust toolchain. Install bubblewrap with `sudo apt install bubblewrap`, `sudo dnf install bubblewrap`, or `sudo pacman -S bubblewrap`. Kernel namespaces must be available. Offline verification also requires Python 3 with `pycryptodomex` and `ecdsa`, plus Node.js. Dashboard JavaScript regressions use Node's built-in VM/assert modules with no npm packages. The dashboard server itself does not require Node.js.

Build the CLI using the locked, cached dependencies:

```bash
CARGO_NET_OFFLINE=true cargo build -p host-proxy --bin signet-proxy --locked
```

Live HTTPS requests use installed `curl` with its personal config disabled. Live Git uses installed Git. The locked build uses the same workspace dependencies for both offline and live modes.

<a id="berlin-demo-sequence"></a>

## Signet demo sequence

Use one release task with a disposable repository such as `epicexcelsior/signet-demo`. The physical runs verified provider writes, Devnet confirmation, and an OpenCode-initiated Git push. [Current evidence](CONTEXT.md#active-stage-gate)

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

For the live Git push, use the [complete startup and verification sequence](#prove-one-agent-push). The verifier reads GitHub before the agent starts, compares the reviewed commit with that starting SHA, verifies the pinned ALLOW receipt and audit checkpoint, and reads GitHub again. It rejects a no-op push and reports both SHAs. Avoid concurrent writers: the two reads alone do not identify which writer changed the branch. A later branch update makes the final check fail.

For saved trusted dashboard snapshots, pass `--review PATH --result PATH --before-sha SHA` with the original playground and signer pin. The starting SHA is operator-provided evidence, not a fresh independent read. Old recordings without an OpenCode run ID also require `--allow-legacy-run-id` and cannot independently correlate the two snapshots to the same agent run. Dashboard snapshots, Kev service identity, and gateway-event records are host evidence, not signed attestations; protect their provenance and check the Kev terminal. The pinned receipt signs the action digest and decision.

#### Demo Kev with Dabao

Kev is optional model advice that can raise the requested tier. Dabao still applies policy and signs the physical decision.

| Dashboard status | What it proves |
| --- | --- |
| **Local rules** | Signet ran deterministic host rules. No model was called. |
| **Service answered** | Signet accepted a response from the configured endpoint. Check the serving terminal to confirm which model produced it. A test fixture can also return this status. |
| **Unavailable · Review required** | No usable model answer arrived within the request deadline. The host asks for at least T2 review and preserves any higher tier. |
| **Kev off · Strict** | The host skipped Kev and used its baseline policy. |

Actual Kev-0.8B plus physical T2 approval released a GitHub push; the independent GitHub read matched. [Bench evidence](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-11--local-kev-with-usb-mission-control)

1. Keep the [Kev checkout](https://github.com/jaredpalmer/kev#run-it-locally) in a regular project directory. In that checkout, run the command under **How it works → Kev demo commands → Start Kev**. Wait for Kev to listen on port 8009. The pinned 0.8B model downloads its weights on first use and retains them in the Hugging Face cache.
2. From the Signet checkout, copy **Rehearse in simulator** or **Start with Dabao**. The latter uses `/dev/ttyACM0` and the script's default signer pin unless you set `SIGNET_EXPECTED_PUBKEY`. Finish any existing review and stop the previous USB dashboard before starting another. Restart the dashboard after rebuilding the binary so bubblewrap can mount the current executable. These commands exercise a scratch Git repository. The per-session playground contains disposable Git and receipt data. Kev's source and weights persist across sessions.
3. In **Smart (Kev)**, choose **Push GitHub** and open the Kev status link. Show the endpoint's assessment and requested tier. The model may keep the existing tier. Press **DENY** on the board, then show **Audit Chain** and the verified signed denial. The Git result remains blocked. In simulator mode the receipt belongs to the simulator.
4. Switch to **Strict** and repeat the same push. **Kev off** and the same hardware review demonstrate that authorization works independently. If the model stalls during the demo, finish the active review and continue in Strict. Mission Control waits up to 4 seconds for a loopback HTTP Kev response before requiring review; HTTPS and other callers retain the 1.5-second default.

Once the basic path is clear, **Run OpenCode Agent** shows the sandboxed workflow. Its default task reads the issue, commits a small change, and requests a protected push. It also requests a release webhook alert when a live webhook URL is configured. Without one, including in the scratch playground, the default task omits the alert. Issue reads skip Kev; the protected actions carry separate approval decisions. Live terminal shows OpenCode output, and **How it works → Host log** shows Kev's normalized verdict or failure and the tier decision. The standalone `run-opencode-demo` CLI retains its alert request in the default task; provide a custom prompt for GitHub-only runs.

To see the last Kev assessment in a terminal while the USB dashboard is running:

```bash
curl -fsS http://127.0.0.1:8787/api/state |
  jq '.kev | {source, verdict, choice_probability, risk_percent, starting_tier: .floor, requested_tier: .tier}'
```

`KevLive` marks a service response. Read `verdict` as model advice. Native Kev answers two independent questions. The choice with the highest probability wins, even below 50%. The risk score is an ordinal rating from 0 to 2, multiplied by 50 and rounded up. Signet takes the highest tier required by the choice, score and policy floor. An `allow` answer cannot lower a force push below T3. Only a verified, matching physical approval can release that push.

An unsigned `KILL_SWITCH` blocks the request. The host records the rejection as an unverified gateway event. It contributes no signed audit row. Re-arm the device and request a fresh review when ready.

For USB, use the already-wired Dabao running `signet --hw-all`. Stop other processes polling its USB serial port. Set `usb` to the Xous serial path and `pin` to the verified signer public key. Close the red toggle to arm and run `doctor`. [Signer and bench evidence](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c)

```bash
target/debug/signet-proxy doctor --usb "$usb"
demo="$(mktemp -d /tmp/signet-cockpit-usb.XXXXXX)"
target/debug/signet-proxy serve --port 0 --usb "$usb" --expected-pubkey "$pin" --playground "$demo"
```

Compare the amber display with Dabao while turning the dial and pressing OK or DENY. The browser paints the same OLED bytes and shows physical button levels in USB mode. A blank mirror with a working heartbeat means the device has yet to supply a framebuffer. If the link pauses after receiving a frame, the browser keeps that image and labels it as paused. For a live STOP rehearsal, start **Force Push** in **More tests & shell**, then flip the red toggle during review. Confirm the Git ref is unchanged and the unsigned STOP response adds no signed audit row. Use a fresh simulator for payment rehearsals. [Current hardware budget](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules)

Use `serve --live` to enable configured external gateways. Confirm provider effects in the **Result** column after approval. Webhook delivery shows the HTTPS host and accepted HTTP status. The destination URL stays in the private live configuration.

The dashboard listens only on localhost. A playground lock permits one writer; finish or deny a pending action before resetting. Reset replaces its keys, commits and audit history. USB mode requires a trusted signer pin and accepts physical input only. [Dashboard boundaries](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

### Command-line sandbox

```bash
target/debug/signet-proxy reset-playground
scripts/signet-run.sh --sim --non-interactive -- /bin/sh -c \
  'test ! -s .env && test -z "$(ls -A "$HOME/.ssh")" && pwd'
```

The default playground is `/tmp/signet-playground`. Reset creates scratch Git history, private fixture keys and an empty audit database. Use `--dir PATH` for reset and matching `--playground PATH` for the runner. `--reset` combines initialization with startup. Reset destroys prior disposable state and refuses unowned directories or symlinks.

The runner starts an ephemeral gateway and removes its socket when the shell exits. `--socket PATH` selects an existing private listener. The agent sees `/workspace` and the gateway socket; credentials and provider clients stay on the host. [Isolation contract](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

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

Only the trusted host loads this file. Keep credentials outside the playground, worktree and socket directory. The sandbox receives neither the file nor its environment. [Credential boundary](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

For a GitHub-only Mission Control demo, set `SIGNET_GH_REPO` and `SIGNET_GH_PAT` in the private live configuration and omit `SIGNET_WEBHOOK_URL`. Follow the [startup and verification sequence](#prove-one-agent-push); the dashboard task omits the webhook alert.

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

Use the already-wired Dabao running `signet --hw-all`. Identify its Xous USB port and the [previously recorded signer public key](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-09-pm--sprint-1-full-silicon-gate-passed-bench-all-smoke--signet---hw-all-over-usb-c). Set `usb` and `pin` to those values. Close the red toggle to arm and run `doctor`. Continue once the OLED and heartbeat both report armed. This check uses a tool approval and consumes zero payment ticks.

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

Default cluster is `devnet`. Omitting `--blockhash` uses an offline placeholder. Mission Control without `--live` uses this offline path; `--live` enables configured external gateways. The December 10 USB run verified real Dabao approval and offline signing with the host's Ed25519 key. [Bench evidence](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-10--additional-usb-payment-and-solana-checks)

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

Use `--live-devnet --keypair PATH` to use the direct devnet path without a live configuration file. Use `--rpc-url` only for public endpoints. When the transaction has already been signed and an RPC step fails, the direct CLI preserves the signed transaction, signature, explorer link, and `broadcast_error` in JSON before exiting nonzero. The sandbox client returns the same recovery fields. Look up the signature before requesting another approval. A physically approved 0.001 SOL transfer finalized on December 10. [Live transfer evidence](archive/LAB_LOG_BRINGUP_2026_12.md#2026-12-10--live-external-integrations-proof-on-physical-dabao-github-webhook-solana-devnet)

## Firewall an MCP server

```bash
target/debug/signet-proxy mcp-proxy \
  --db /tmp/signet-playground/audit.db \
  --sim-key-file /tmp/signet-playground/secrets/sim.key \
  --non-interactive -- /path/to/trusted-mcp-server
```

The proxy relays newline-delimited JSON-RPC in both directions. Blocked requests never reach upstream; allowed lines remain unchanged. Notifications receive no response. Unknown tools require T2 and destructive/payment aliases T3. Parse/shape/param errors use standard JSON-RPC codes; blocked requests use `-32001` with `SIGNET BLOCKED:`. Each direction is limited to 65,536 bytes per line; stderr carries diagnostics.

The action digest covers the complete canonical tool request. Summaries truncate after 384 UTF-8 bytes with an explicit marker; inspect full arguments on the trusted host before approval. Trust the upstream tool implementation and restrict its roots. The subprocess drains pending writes and gives upstream two seconds to exit on agent EOF. [Firewall boundary](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)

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

## Saturday silicon check

Use the verified USB breadboard and the recorded HMV91R signer pin. Stop all serial clients. Keep the ESP32 disconnected. Use the existing private live configuration for the disposable `epicexcelsior/signet-demo` repository. The test can publish a commit to that repository. Deny the separate alert prompt. No payment is needed.

### Flash and test fresh starts

With BAOCHIP unmounted, press RESET to enter boot1 if needed. Confirm the BAOCHIP volume is present. In Bash at the Signet root, run the full paired update. Keep USB connected.

```bash
CARGO_NET_OFFLINE=true ./scripts/flash_dabao.sh signet --hw-all --full
```

Wait for the helper to finish syncing and confirm unmount. If BAOCHIP remounts, sync and unmount again. Only then press PROG. Confirm Bit appears and close the toggle to ARMED. With OLED telemetry running, test 20 fresh processes without retries. Allow about 45 seconds. Each fresh Linux Xous connection drains pending input for 2.2 seconds within the 3-second deadline. Mission Control keeps its server connection open.

```bash
(
  set -e
  for i in {1..20}; do
    printf '%02d ' "$i"
    ./target/release/signet-proxy doctor --usb /dev/ttyACM0 --timeout-ms 3000
  done
  echo '20/20 armed'
)
```

If doctor reports boot1 (6196), check that BAOCHIP is safely unmounted after sync. Press PROG once if the display is blank. If Bit is already running, use `sudo usbreset 1d50:6196` and confirm `lsusb -d 1d50:6197` before restarting the test. Stop on any timeout, missing display, disarmed reading or unexpected spend change. A heartbeat does not verify the signer or prove rejection of a second process. Keep the separate [keystore bench check](../scripts/patches/README.md) open until measured.

### Rehearse locally with physical review

With Kev running on port 8009, use this self-contained command from the Signet root. It checks the board, pins the recorded signer and starts Mission Control with disposable Git state.

```bash
./scripts/signet-demo.sh --ui --usb /dev/ttyACM0 --kev-url http://127.0.0.1:8009
```

Open [Mission Control](http://127.0.0.1:8787). Request a Git push and press DENY on Dabao. Confirm the signed denial and unchanged scratch branch. Stop the server with Ctrl+C before another USB test.

### Prove one agent push

Check `curl -fsS http://127.0.0.1:8009/v1/models` for `kev-latest`. If Kev is offline, start the existing checkout in another terminal from the Signet root and wait for port 8009.

```bash
(cd ../kev && OMP_NUM_THREADS=4 MKL_NUM_THREADS=4 uv run --locked --no-dev --extra serve python -m kev.serve --run jaredpalmer/kev-0.8b@v1.0 --device cpu --port 8009)
```

Install Python 3 with PyCryptodomex and the GitHub CLI, authenticate `gh` for repository read access, and build `target/release/signet-proxy`. Configure `SIGNET_GH_REPO` and `SIGNET_GH_PAT` in the private live configuration; omit `SIGNET_WEBHOOK_URL` for a GitHub-only run. Stop any previous USB dashboard and use the correct device path and verified pin. From the Signet root, paste this block into one Bash shell. It starts Mission Control in the background. The verifier below uses the same playground and pin.

```bash
proxy=./target/release/signet-proxy
usb=/dev/ttyACM0
pin=02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b
demo=$(mktemp -d /tmp/signet-saturday.XXXXXX)
"$proxy" serve --usb "$usb" --expected-pubkey "$pin" --playground "$demo" \
  --port 8787 --live --kev-url http://127.0.0.1:8009 &
dashboard=$!
```

Open [Mission Control](http://127.0.0.1:8787). Confirm live GitHub synchronization and the disposable repository, select **Smart (Kev)**, and keep the dashboard idle. In the same Bash shell, start the verifier:

```bash
python3 scripts/verify_demo.py --playground "$demo" --expected-pubkey "$pin"
```

Wait for the verifier to print the starting GitHub SHA and ask for **Run OpenCode Agent**; then select it. When the verifier captures the review, confirm the local Kev terminal served the request and compare the commit, branch and remote on Dabao. Scroll through each page. For T2 hold OK; for T3 dial and confirm the two digits, then press OK again. Deny any subsequent alert. Wait for the verifier to report the result, including both GitHub SHAs and the audit checkpoint. Stop the server with `kill "$dashboard"` when finished.
