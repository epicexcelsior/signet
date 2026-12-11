# Historical secret scan: initial December 11 snapshot

Superseded by the [current scoped audit](../SECRET_AUDIT.md). The initial FAIL was for an unconfirmed notification topic, subsequently confirmed by the owner as public and disposable. The original scanner and result remain below as reproducible evidence, not the current publication verdict.

**VERDICT: FAIL**

Audit date: 2026-12-11. Audited HEAD: `87663363390d7e9605f5775d0aaf9e8dade8cb1c`.
Scope: all commits and objects reachable from all local Git refs at scan time, including deleted historical content. The checkout was clean before implementation. This is a repository-history secret audit, not an application vulnerability audit or certification.

Scanned **26 commits, 472 objects: 26 commit objects, 178 trees, 268 blobs**. Both `git log -p --all` and every object returned by `git rev-list --all --objects` were scanned. No external credential files, credential services, or live endpoints were read or tested. No remote was fetched or modified.

## Publication blocker

A complete **live ntfy notification topic URL** is committed in `docs/LAB_LOG.md:374`, introduced in commit `87663363390d7e9605f5775d0aaf9e8dade8cb1c` (blob `6eb12a8675b1699329ad34f3a2e28910af2d360d`). It is described as the destination of a successful physical demo webhook, rather than a synthetic test endpoint. The URL is intentionally omitted here.

The repository calls it a demo topic, but does not establish that it is deliberately public, retired, or protected with authentication. Its privacy and current access controls are **unverified**. FAIL is a conservative pre-public release verdict for this unresolved live notification capability; it is not a claim that a PAT or signing key leaked, or that unauthorized access was demonstrated. The owner should retire/rotate the topic or explicitly establish that it is public and carries no confidential messages before publication. Removing the current line alone does not remove its history. History rewriting and changes to the lab log are outside this worker’s file ownership and were not performed.

## Categorized results

Counts are regex occurrences, not distinct credentials. Patches repeat additions/removals; object counts include each reachable object once. Broad authorization matches include EIP-3009 type names.

| Class | Patch matches | Object matches | Review result |
| --- | ---: | ---: | --- |
| GitHub token prefixes (`github_pat_`, `ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_`) | 0 | 0 | No candidate token. Fake PAT constants use explicit fixture names. |
| Helius / RPC query credentials (`helius-rpc`, `api-key=`) | 8 | 6 | Benign format strings and redaction assertions in `crates/host-proxy/tests/live_integrations.rs` and `cockpit_server.rs`. Values come from explicitly fake `RPC_KEY` constants; example hosts and an empty query-marker assertion are not provider credentials. |
| OpenRouter / LLM prefixes (`sk-or-`, `sk-proj-`, `sk-ant-`, long `sk-`) | 0 | 0 | No candidate key. |
| PEM private keys (generic, RSA, EC, OpenSSH) | 0 | 0 | No private-key block. |
| Literal Solana 64-byte decimal arrays | 0 | 0 | No serialized literal keypair. Runtime fixture keypairs are generated, not committed. |
| Raw 32-byte hex, with or without `0x` | 396 | 664 | Reviewed contexts: Cargo package checksums; audit genesis/head hashes; challenge IDs, nonces and action digests; EIP-712 golden hashes; signature r/s values and secp256k1 group-order constants. No real private scalar found. |
| Webhooks, ntfy, authorization headers | 21 | 26 | One unresolved live ntfy topic as above. Discord URL uses `WEBHOOK_TOKEN` = an explicitly fake fixture string. Slack, example-host and ntfy test URLs are payload-format fixtures. Authorization/Bearer construction uses variables or fake fixture credentials; no literal real auth header found. |
| AWS `AKIA` access-key IDs | 0 | 0 | No candidate key. |
| Dotenv and `signet-live.env` content references | 92 | 121 | Documentation, ignore entries, Rust environment methods and tests of masking/private temp files. No such tracked credential file in any reachable object path. |

Additional source review distinguished repeated-byte signing seeds (for example test arrays of one byte repeated 32 times) from real host keys. `crates/host-proxy/tests/end_to_end.rs`, `live_integrations.rs` and `gateways_and_sandbox.rs` construct deterministic signers for tests. `playground.rs` generates fixture keypairs and simulator secrets with `OsRng` into a runtime secrets directory. Public signer pins, public Solana addresses and transaction signatures in evidence are not private keys. Golden-vector and independent-verifier hashes agree in purpose with their assertions; none is a signer secret.

## Reproduction

Run from the repository root on the same ref snapshot. These commands completed with exit **0**, except the path-name search with no matches (exit **1**, expected):

```sh
git rev-parse HEAD
git rev-list --all --count
git rev-list --all --objects | wc -l
git log -p --all
git rev-list --all --objects
git rev-list --all --objects | rg "(\.env($|[ .])|signet-live\.env|keypair|\.pem$|\.key$)"
git check-ignore .env nested/.env .env.production signet-live.env signer.json secrets/keypair.json demo.key
```

The exact content scanner below was run as `python3 /tmp/signet-secret-scan.py` (exit **0**). Save this block at that path to reproduce; it reads Git objects through `git cat-file -p`, scans multiline arrays, and prints redacted contexts and fingerprints rather than secret values. Its scratch JSON contains only redacted contexts. All numeric matches were reviewed, including historical object versions. Git object enumeration also scans commit messages and tree entries. The script runs `git log -p --all` directly; this is not a working-tree-only grep.

```python
import subprocess, re, json, collections
def git(*a): return subprocess.check_output(['git', *a])
patterns = {
 'github': r'github_pat_[A-Za-z0-9_]*|gh[pousr]_[A-Za-z0-9_]*',
 'helius': r'helius-rpc[^\s"<>]*|api-key=[^\s"<>]*',
 'llm': r'sk-or-[A-Za-z0-9_-]*|sk-proj-[A-Za-z0-9_-]*|sk-ant-[A-Za-z0-9_-]*|sk-[A-Za-z0-9]{20,}',
 'pem': r'BEGIN (?:RSA |EC |OPENSSH |)PRIVATE KEY',
 'solana': r'\[\s*\d{1,3}(?:\s*,\s*\d{1,3}){63}\s*\]',
 'hex': r'(?<![A-Za-z0-9])(?:0[xX])?[0-9a-fA-F]{64}(?![A-Za-z0-9])',
 'webhook': r'https://(?:hooks\.slack\.com/services/|(?:discord(?:app)?\.com)/api/webhooks/)[^\s"<>]*|ntfy\.sh[^\s"<>]*|Authorization[^\n]{0,160}|Bearer[^\n]{0,160}',
 'aws': r'AKIA[A-Z0-9]{16}',
 'env': r'(?:signet-live\.env|(?<!\w)\.env(?:\.[\w.-]+)?)',
}
rx={k:re.compile(v) for k,v in patterns.items()}
patch=git('log','-p','--all').decode(errors='replace')
print('PATCH_COUNTS',json.dumps({k:len(v.findall(patch)) for k,v in rx.items()}))
objects=git('rev-list','--all','--objects').decode().splitlines()
counts=collections.Counter(); hits=[]; types=collections.Counter()
for entry in objects:
 oid,_,path=entry.partition(' ')
 typ=git('cat-file','-t',oid).decode().strip(); types[typ]+=1
 data=git('cat-file','-p',oid).decode(errors='replace')
 for kind,pat in rx.items():
  matches=list(pat.finditer(data))
  if matches:
   counts[kind]+=len(matches)
   for m in matches:
    line=data.count('\n',0,m.start())+1
    # Keep raw values in memory only. Output a token fingerprint and safe context.
    import hashlib
    start=data.rfind('\n',0,m.start())+1; end=data.find('\n',m.end())
    context=data[start:end if end>=0 else len(data)]
    for r in rx.values(): context=r.sub('<REDACTED>',context)
    hits.append(dict(kind=kind,oid=oid,path=path,line=line,fp=hashlib.sha256(m.group().encode()).hexdigest()[:12],context=context[:250]))
print('OBJECT_TYPES',json.dumps(types)); print('OBJECT_COUNTS',json.dumps(counts))
with open('/tmp/signet-secret-hits.json','w') as f: json.dump(hits,f,indent=2)
for kind in rx:
 subset=[h for h in hits if h['kind']==kind]
 unique={ (h['fp'],h['context']):h for h in subset }
 print('CLASS',kind,'unique_contexts',len(unique))
 for h in unique.values(): print(json.dumps(h))
```

Refs at scan time (later worker commits and concurrent branch additions require a fresh scan):

```text
refs/heads/epicexcelsior/cockpit-live ff69b7b551aeafc28710bc36a06e0551a72d1943
refs/heads/epicexcelsior/docs-prune 809f14ebe1753be1f13b5c22664089ae4fb151b8
refs/heads/epicexcelsior/live-core ad0e4ea7c6cf5adc0c262a1d841553ac40ead46d
refs/heads/epicexcelsior/w1-oled-bit 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/epicexcelsior/w2-playdate-ui 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/epicexcelsior/w3-opencode-kev 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/epicexcelsior/w4-audit-tiler 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/feat/berlin-cockpit-and-c6 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/feat/bit-playdate-opencode 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/heads/master 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/remotes/origin/HEAD 87663363390d7e9605f5775d0aaf9e8dade8cb1c
refs/remotes/origin/master 87663363390d7e9605f5775d0aaf9e8dade8cb1c
```

## Pre-public checklist

- [ ] Resolve the ntfy publication blocker above; do not treat this report as approval to publish.
- [ ] Keep `~/.config/signet-live.env` and real Solana keypairs outside the repository and all sandbox mounts, mode `0600`. Never copy their contents into logs, reports or command history.
- [ ] Confirm ignore coverage before staging. Current `.gitignore` covers `.env` (including nested names) and `*.key`, but **does not cover** `.env.production`, `signet-live.env`, `signer.json`, or `secrets/keypair.json` in the tested paths. Expand coverage in a separately owned change or keep these files outside the repo. Ignore rules never remove already committed history.
- [ ] Re-run the audit on the final integrated refs immediately before publication; this snapshot predates this report and the tiler commit.
- [ ] Review any newly added refs/tags, Git LFS payloads or submodule repositories separately. Unreachable/dangling objects, reflog-only history, ignored/untracked files, external `_refs/` checkouts and remote refs not present locally are outside this scan.
- [ ] If any real credential is subsequently found, revoke/rotate it first, record only commit/path identifiers, and coordinate history cleanup across all published copies.

## Local verification

**COMPILED / SIMULATED** (shell-level checks; no silicon operation): `bash -n scripts/signet-demo.sh`, `./scripts/signet-demo.sh --help`, `python3 /tmp/signet-tiler-test.py`, and `git diff --check` each exited **0**. The isolated confirmation harness used `/dev/null` and a pseudo-TTY with mock GUI/WM commands: non-TTY, `n`, blank and `Yes` skipped without any GUI calls; `y`, `Y`, `yes`, `YES` passed the guard, selected Hyprland first, and a simulated WM failure remained non-fatal. The helper is tested in isolation to avoid starting the simulator server or building the binary. `shellcheck scripts/signet-demo.sh` exited **1** solely for the existing SC2016 informational diagnostic on the CLI proof’s intentionally single-quoted child-shell script; no other diagnostics remain. Actual desktop placement on Hyprland, Sway, X11 and tmux remains unverified on a live desktop; approved startup failures log a warning and let the existing demo continue.

The tiler opens dedicated Chromium/Chrome and terminal windows and addresses only those windows. Its tmux fallback creates a separate Signet window and opens the URL in the external browser; tmux cannot tile a graphical browser pane. Existing CLI mode still runs its scripted proof and requires a separately running UI server for Mission Control. The ready terminal prints the matching sandbox command without executing it or loading host credentials.
