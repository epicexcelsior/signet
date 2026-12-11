# Repository secret audit

**PASS — no real credentials detected in the scanned local Git history or nonignored working-tree files.** This is a scoped secret scan, not a vulnerability assessment, publication authorization or proof that no secret exists.

Scanned December 11, 2026 at HEAD `9de4f7173501f23390eb25dbbafeee1cac310d33`: **38 commits and 712 reachable objects** (38 commits, 273 trees, 401 blobs). The scan covers `git log -p --all` and every object from `git rev-list --all --objects`. No credential services, live endpoints or external secret files were accessed; no remote was fetched or modified.

## Findings

The owner confirmed that the historical ntfy destination was a **public disposable demo topic**. It is not a private credential or unresolved publication blocker. Its URL is omitted from current documentation and the archived lab log; it remains in Git history. **Rotate the topic before another live run** and send no confidential data to it. This supersedes the [initial conservative FAIL](archive/SECRET_AUDIT_2026_12_11.md), which was based on unknown owner intent.

| Candidate class | Reachable-object regex matches | Review |
|---|---:|---|
| GitHub token prefixes | 7 | Prefix names and scanner patterns inside the earlier audit itself; no token value. |
| LLM key prefixes | 6 | Prefix names and scanner patterns inside the earlier audit itself; no key value. |
| RPC query credentials | 18 | Fake fixture variables, example hosts, assertions, earlier audit patterns. |
| Webhooks / authorization text | 70 | Public disposable topic; fixture endpoints/tokens; variable-based header construction; EIP-3009 type names; audit prose. |
| Raw 32-byte hex | 694 | Package checksums, public hashes, nonces, digests, signature components and cryptographic constants; no real private scalar found. |
| PEM keys / Solana literal keypairs / AWS access-key IDs | 0 | No candidate in these patterns. |
| Dotenv references | 226 | Documentation, ignore rules, APIs and masking tests; no tracked real credential file detected. |

Counts are regex occurrences, not unique credentials. Deterministic repeated-byte signing seeds belong to tests; runtime simulator and fixture keypairs are generated. Public signer pins, public Solana addresses and transaction signatures are not secret keys.

## Reproduce and scope

The exact scanner and its initial results are retained in the [historical scan’s reproduction section](archive/SECRET_AUDIT_2026_12_11.md#reproduction). Copy the Python block to a fresh local temporary file, replace its fixed scratch-output filename with a unique temporary path, and run from the repository root. It redacts candidate contexts and fingerprints values before output.

Both history and working-tree scans exited `0`. The working-tree scan also covered files from `git ls-files --cached --others --exclude-standard` and found the same candidate classes. Retain redacted results locally.

Record the ref snapshot with `git rev-parse HEAD`, `git rev-list --all --count` and `git rev-list --all --objects`. Later commits, refs and edits require another scan. This scan excludes ignored files, unreachable/reflog-only objects, remote refs absent locally, Git LFS payloads, external `_refs/` checkouts and submodule history.

Keep real live-env files and keypairs outside the repository and sandbox mounts with mode `0600`; verify ignore coverage before staging. Ignore rules do not remove history. If a real credential is found, rotate/revoke it before coordinating cleanup across published copies. [Runtime boundary](THREAT_MODEL.md#host-sandbox-and-privileged-gateways-milestone-1)
