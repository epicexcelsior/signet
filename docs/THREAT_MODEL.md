# Signet threat model

Require risk-proportional approval before a protected external effect. The agent is untrusted; the host OS, gateway, configured providers and authentic firmware are trusted. A compromised trusted host can misrepresent tool summaries, bypass a software hook, or steal its own provider and Solana keys. Signet does not claim to contain that host. [Current proof](CONTEXT.md) · [Protocol](PROTOCOL.md)

## Trust boundaries

| Boundary | Guarantee and limit |
|---|---|
| Agent → host gateway | Linux bubblewrap removes direct network/credential access. A private Unix socket accepts intents, never caller-selected signer, remote or audit paths. The gateway holds credentials and executes verified approvals. |
| Host → `signet-comms` | Treat USB NDJSON as untrusted. Enforce frame bounds and deadlines; telemetry has no approval authority. |
| `signet-comms` → `signet-vault` | Xous MMU separates process memory; bounded IPC carries requests. The vault’s single named IPC connection is first-come, not caller authentication, so another process can occupy it and deny service. |
| Apps → keystore | Unmodified Dabao keystore permits arbitrary clients. The Signet patch checks kernel-authenticated PID 9 for app key index 140 (physical slot 524) and OWC 129, reserves PID 9 after exit, and rejects layout drift. This depends on the matched verified system/app images and trusted boot. **COMPILED / SIMULATED; PENDING ON SILICON.** [Exact ACL contract and tests](../scripts/patches/README.md) |

The patch is verified against pinned Xous `96ea02190b47568068e36793f96078f8274b035a`. It protects the named key/counter, not all keystore resources, and does not authenticate remote firmware. A full matched-image flash and a distinct attacker-process denial test are still required.

## Threats and controls

| Threat | Control and residual risk |
|---|---|
| Prompt injection requests a protected write | The sandbox agent must use the gateway. Exact action hashing, host risk floors and device review bind approval to the intended action. Hook-only use still trusts the host to run the hook. Tool classification is a heuristic, not proof of shell semantics. |
| Model advice downgrades authorization | Kev may raise a tier and cannot lower the baseline. Unavailable advice requires at least T2. Strict mode skips Kev. A responding endpoint can be a fixture; actual model identity requires separate evidence. |
| Hostile x402 fields or repeated small payments | Dabao hashes the structured token domain, recipient, amount, interval and nonce; policy applies a domain-bound recipient allowlist. Hardware one-way counters preserve the spend floor. The ceiling limits automatic approval; reviewed higher-tier spending may exceed it. [Quota](CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules) |
| Replay or transport failure | Receipt verification binds signer pin, challenge ID, action digest, floor, decision and expiry. The device has a volatile 256-nonce window. The gateway durably consumes a challenge before execution; deletion of its DB removes that replay defense. Errors, invalid/unsigned approvals and link loss block execution. |
| Physical STOP | STOP cancels approvals still pending on Dabao; host cancellation remains latched per prompt even after re-arming. It cannot revoke a signature already released or reverse an external action. |
| Audit edit or deletion | Signed receipts plus a hash chain detect altered authenticated fields and broken links. Completeness requires a separately retained checkpoint. [Audit guarantees](#audit-completeness-and-signer-identity) |

### Payment proof and STOP boundary

The x402 fixture verifies signature recovery against the receipt signer, but does not require that signer to equal its fixed payer address. Real ERC-3009 acceptance requires payer authorization at the token contract and contract-enforced nonce/expiry. The fixture proves policy and signature creation; USDC chain settlement remains unverified. Solana Devnet settlement was independently demonstrated through a different, host-signed path. [Protocol](PROTOCOL.md) · [ERC-3009](https://eips.ethereum.org/EIPS/eip-3009)

### Audit completeness and signer identity

Use `--expected-pubkey` to pin receipt identity. A valid prefix can survive tail deletion and an empty database can verify as empty. Keep a trusted head outside the database and pass `--expected-head`, or use `--expected-min-rows` for a lower bound only. The unkeyed hash chain can be rebuilt around retained signed rows and changed host-only fields, so a signer pin alone does not establish completeness.

Every received decision is recorded before execution. Signed receipts occupy `audit_log`; unsigned STOP, transport failures and read observations occupy `gateway_events`, which is neither device-authenticated nor hash-chained. A crash after challenge consumption can require fresh physical approval even when the external action never occurred. After an uncertain network result, inspect the provider before retrying.

## Host sandbox and privileged gateways (Milestone 1)

Bubblewrap is mandatory: private network/PID namespaces, empty home, private temporary/run/device directories, read-only OS and writable `/workspace`. Only the scratch tree and private socket directory cross writable. Existing top-level dotenv files and configured credential paths are masked. Arbitrary nested files and committed history are not secret-scrubbed; do not put credentials in the worktree. OpenCode additionally receives a private egress socket restricted to configured HTTPS model hosts. [Setup](SANDBOX_GATEWAYS.md)

Live env/keypair files stay on the host with mode `0600`. Git’s PAT-derived header is scoped to the trusted Git child environment and GitHub HTTPS origin; it stays out of argv and repository config. HTTPS clients use private temporary curl configs. The sandbox receives neither secret files nor inherited credential environment.

Git approval binds remote, branch, force flag and exact commit. The host copies objects through descriptor-anchored non-symlink paths into a private bare repo and pushes directly, without agent Git config, hooks or alternates. Local state is restricted to `/tmp`; SSH remotes are rejected. Configured remote hooks remain trusted. GitHub issue reads bypass review as host observations; issue writes, webhook sends and transfers require verified approval. Live external effects passed on December 10–11. [Evidence](LAB_LOG.md)

Solana uses a host-computed digest of asset, exact amount, recipient, cluster, sender, blockhash and complete serialized message. Dabao signs the secp256k1 approval receipt; the trusted host then loads its Ed25519 key, signs and verifies the transaction. This is not native Dabao Ed25519 signing. The live path checks devnet genesis and confirmed blockhash, then trusts the configured RPC for confirmation; failures after signing preserve recovery fields. Devnet USDC needs existing associated token accounts. Solana consumes no x402 ticks.

The MCP firewall relays both directions, forwards approved bytes unchanged, blocks dangerous/unknown calls and hashes the complete canonical request. Its display can truncate arguments with an explicit marker; inspect full arguments on the trusted host before approval. Trust the upstream tool implementation and restrict its roots: read-only classification does not prevent disclosure from data it can access. [MCP operation](SANDBOX_GATEWAYS.md#firewall-an-mcp-server)

Mission Control binds IPv4 localhost with strict Host/Origin checks, bounded requests and text-node rendering. It has no user authentication; other local processes can call it. Simulator input is rejected in USB mode. One worker/lock owns each action/playground, reset holds the lock, slow SSE readers cannot block signing, and server/revision identifiers prevent stale reconnect updates. Tamper probes operate only on fresh private copies. [Dashboard runbook](SANDBOX_GATEWAYS.md#mission-control-dashboard)

## ESP32-C6 BLE radio bridge boundary (Milestone 3, standalone)

The separate Rust ESP32-C6 firmware holds zero keys and grants no approval. BLE peers are untrusted; it rejects long/oversized writes, bounds NDJSON and clears buffers on disconnect. Standalone BLE loopback is **LIVE ON SILICON**. Host BLE and relay features are opt-in. PC11/PB3 have no native UART and no existing BIO UART; the proposed link and `hw-ble-uart` remain deferred. Any future radio path must preserve pinned Dabao receipt verification. [Bridge status](../esp32c6-bridge/README.md)

## Physical and firmware limits

Perfboard and new paired ACL/USB image acceptance remain **PENDING ON SILICON**. Prior wired approvals do not establish these new properties. [Physical acceptance](SANDBOX_GATEWAYS.md#saturday-silicon-check)

Developer-image replacement erases Baochip secrets and advances its developer-mode counter subject to wear limits. Current Signet keys lack collateral-backed wrapping. A countersigned boot1, private collateral derivation and lockdown are future work. Collateral slots 261–263 are private; 264 exposes public introspection. Kernel compromise, fault injection, side channels and physical extraction are outside the current proof. Signing uses software `k256`; hardware PKE and glitch hardening remain [roadmap work](ROADMAP.md#silicon-hardening). [Upstream secure boot](https://github.com/betrusted-io/xous-core/blob/96ea02190b47568068e36793f96078f8274b035a/README-baochip.md)
