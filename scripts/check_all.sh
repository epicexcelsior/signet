#!/usr/bin/env bash
# Offline host/simulator checks only: no flashing, USB exchanges, or hardware OWC writes.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$REPO_ROOT"
export CARGO_NET_OFFLINE=true

echo '[1/8] Workspace tests (protocol, sandbox/gateways, cockpit HTTP/SSE)'
cargo test --workspace --locked

echo '[2/8] Clippy'
cargo clippy --workspace --all-targets --locked -- -D warnings

echo '[3/8] Formatting'
cargo fmt --all -- --check

echo '[4/8] Shell syntax (every script, including signet-run.sh) and cockpit CLI'
for script in scripts/*.sh; do
  bash -n "$script"
done
target/debug/signet-proxy serve --help >/dev/null

echo '[5/8] Independent cryptographic verification'
python3 -B scripts/verify_crypto_independent.py
python3 -B scripts/test_verify_crypto_independent.py
python3 -B scripts/test_verify_demo.py

echo '[6/8] Berlin simulator demo (isolated temp dir; zero hardware OWC ticks)'
TMP_DEMO_DIR="$(mktemp -d /tmp/signet-check-all-demo.XXXXXX)"
cleanup_demo_dir() {
  rm -rf "$TMP_DEMO_DIR"
}
trap cleanup_demo_dir EXIT
./scripts/berlin_demo.sh --sim --demo-dir "$TMP_DEMO_DIR"
cp "$TMP_DEMO_DIR/audit.db" "$TMP_DEMO_DIR/audit.before-reuse.db"
demo_reuse_status=0
demo_reuse_output="$(./scripts/berlin_demo.sh --sim --demo-dir "$TMP_DEMO_DIR" 2>&1)" || demo_reuse_status=$?
if [ "$demo_reuse_status" -ne 2 ] || ! cmp -s "$TMP_DEMO_DIR/audit.db" "$TMP_DEMO_DIR/audit.before-reuse.db"; then
  printf 'FAIL: expected demo to preserve the occupied directory (exit=%s)\n%s\n' "$demo_reuse_status" "$demo_reuse_output" >&2
  exit 1
fi
echo 'PASS: demo refused to overwrite existing audit evidence (exit=2)'

echo '[7/8] Static HAL startup-barrier gate (ordering-aware)'
python3 -B -c '
from pathlib import Path
import re

def strip_comments_and_strings(src: str) -> str:
    # Remove block comments, line comments, raw strings, and normal string literals
    # so string/comment text can never satisfy or falsely trigger barrier checks.
    pattern = re.compile(
        r"/\*.*?\*/"
        r"|//[^\n]*"
        r"|r(#*)\".*?\"\1"
        r"|\"(?:\\.|[^\"\\])*\"",
        re.S,
    )
    return pattern.sub(lambda m: "\n" * m.group(0).count("\n"), src)

# Constructors that call non-blocking XousNames::request_connection(SERVER_NAME_BAO1X_HAL).
constructor = re.compile(r"\b(?:Hal|IoxHal|UdmaGlobal|ClockManager)\s*::\s*new\s*\(")
barrier_call = re.compile(
    r"\b(?:signet_oled\s*::\s*)?wait_for_hal\s*\(\s*\)"
    r"|\brequest_connection_blocking\s*\(\s*(?:bao1x_api\s*::\s*)?SERVER_NAME_BAO1X_HAL\s*\)"
)
fn_def = re.compile(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(")

def extract_fn_body(clean: str, fn_name: str) -> str | None:
    for m in fn_def.finditer(clean):
        if m.group(1) != fn_name:
            continue
        brace = clean.find("{", m.end())
        if brace == -1:
            continue
        depth = 0
        for idx in range(brace, len(clean)):
            ch = clean[idx]
            if ch == "{":
                depth += 1
            elif ch == "}":
                depth -= 1
                if depth == 0:
                    return clean[brace : idx + 1]
    return None

# Check every Dabao crate entrypoint/hardware init that invokes HAL constructors directly
# or through helper modules (`controls.rs`, `Ssd1309::init`, `Hardware::new`).
entrypoints = [
    (Path("dabao-app/signet-oled/src/lib.rs"), "init"),
    (Path("dabao-app/oled-smoke/src/main.rs"), "main"),
    (Path("dabao-app/buttons-piezo-smoke/src/main.rs"), "main"),
    (Path("dabao-app/encoder-switch-smoke/src/main.rs"), "main"),
    (Path("dabao-app/bench-all-smoke/src/main.rs"), "main"),
    (Path("dabao-app/signet-comms/src/main.rs"), "main"),
    (Path("dabao-app/signet-vault/src/hardware.rs"), "new"),
]

failures = []
for path, fn_name in entrypoints:
    if not path.exists():
        failures.append(f"{path}: missing expected entrypoint file")
        continue
    clean = strip_comments_and_strings(path.read_text())
    body = extract_fn_body(clean, fn_name)
    if body is None:
        failures.append(f"{path}: missing fn {fn_name}()")
        continue
    b_match = barrier_call.search(body)
    if b_match is None:
        failures.append(f"{path}::{fn_name}: missing blocking HAL startup barrier")
        continue
    c_match = constructor.search(body)
    if c_match is not None and c_match.start() < b_match.start():
        failures.append(
            f"{path}::{fn_name}: HAL constructor {c_match.group(0)!r} appears BEFORE startup barrier"
        )

# Also reject any new unlisted dabao-app/*/src/main.rs calling HAL constructors without a barrier.
listed = {p for p, _ in entrypoints}
for main_rs in sorted(Path("dabao-app").glob("*/src/main.rs")):
    if main_rs in listed:
        continue
    clean = strip_comments_and_strings(main_rs.read_text())
    body = extract_fn_body(clean, "main") or clean
    c_match = constructor.search(body)
    if c_match is not None:
        b_match = barrier_call.search(body)
        if b_match is None or c_match.start() < b_match.start():
            failures.append(f"{main_rs}::main: HAL constructor before/without startup barrier")

if failures:
    raise SystemExit("FAIL: HAL startup-barrier ordering check failed:\n" + "\n".join(failures))
print(f"PASS: verified blocking HAL startup barrier precedes constructors in {len(entrypoints)} Dabao entrypoints")
'

echo '[8/8] xous-core reference checkout is clean'
REFERENCE_STATUS="$(git -C _refs/xous-core status --porcelain)"
if [ -n "$REFERENCE_STATUS" ]; then
  printf 'FAIL: _refs/xous-core has local changes:\n%s\n' "$REFERENCE_STATUS" >&2
  exit 1
fi

echo 'PASS: all offline checks completed (zero hardware OWC ticks)'
