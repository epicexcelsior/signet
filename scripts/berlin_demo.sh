#!/usr/bin/env bash
# One-command offline Berlin demo harness for Signet.
#
# Runs end-to-end verification completely offline (no internet access required):
#   0) Builds release `signet-proxy`
#   1) Creates a local bare Git remote and diverged repo in a fresh scratch directory
#   2) Verifies Dabao link (`ping --usb` in USB mode; `MockTuiTransport` in --sim mode)
#   3) Blocks Claude Code `PreToolUse` `git push --force origin main` (T3 DENY) and
#      verifies the bare remote `main` SHA is untouched
#   4) Runs hostile `x402` demo ($0.05 /api/quote T0 ALLOW + $45.00 /api/trap T3 DENY)
#   5) Verifies the SQLite hash-chained signed audit log (`verify-log`) AND proves
#      that a 1-byte tamper on a copy causes `verify-log` to fail non-zero
#
# Usage:
#   ./scripts/berlin_demo.sh --sim
#   ./scripts/berlin_demo.sh --usb /dev/ttyACM0 [--expected-pubkey <hex>]
#   ./scripts/berlin_demo.sh --help

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEMO_DIR=""

MODE=""
USB_PORT=""
EXPECTED_PUBKEY=""

usage() {
  cat <<'EOF'
Signet Offline Berlin Demo Harness

Usage:
  ./scripts/berlin_demo.sh --sim [--demo-dir <PATH>]
  ./scripts/berlin_demo.sh --usb <PATH> [--expected-pubkey <HEX>] [--demo-dir <PATH>]
  ./scripts/berlin_demo.sh --help

Options:
  --sim                     Run fully automated non-interactive demo against MockTuiTransport
                            (zero hardware OWC ticks burned; use for all rehearsals & CI).
  --usb <PATH>              Run live against a connected CrossBar Dabao USB-CDC device
                            (e.g. /dev/ttyACM0). Fails cleanly if the device is absent.
  --expected-pubkey <HEX>   Optional compressed SEC1 signer public key hex to pin in --usb mode.
  --demo-dir <PATH>         Use a new or empty directory. Default: a fresh /tmp/signet-berlin-demo.* directory.
  -h, --help                Show this usage banner and exit.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --sim)
      if [ -n "$MODE" ]; then
        echo "ERROR: specify only one of --sim or --usb <PATH>." >&2
        exit 2
      fi
      MODE="sim"
      shift
      ;;
    --usb)
      if [ -n "$MODE" ]; then
        echo "ERROR: specify only one of --sim or --usb <PATH>." >&2
        exit 2
      fi
      if [ $# -lt 2 ] || [ -z "${2:-}" ]; then
        echo "ERROR: --usb requires a serial device path (e.g. /dev/ttyACM0)." >&2
        exit 2
      fi
      MODE="usb"
      USB_PORT="$2"
      shift 2
      ;;
    --expected-pubkey)
      if [ $# -lt 2 ] || [ -z "${2:-}" ]; then
        echo "ERROR: --expected-pubkey requires a hex-encoded SEC1 public key." >&2
        exit 2
      fi
      EXPECTED_PUBKEY="$2"
      shift 2
      ;;
    --demo-dir)
      if [ $# -lt 2 ] || [ -z "${2:-}" ]; then
        echo "ERROR: --demo-dir requires a non-empty directory path." >&2
        exit 2
      fi
      DEMO_DIR="$2"
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument '$1'. Run with --help for usage." >&2
      exit 2
      ;;
  esac
done

case "$DEMO_DIR" in
  /|.|..)
    echo "ERROR: refusing unsafe --demo-dir '$DEMO_DIR'." >&2
    exit 2
    ;;
esac

if [ -z "$MODE" ]; then
  echo "ERROR: missing required mode (--sim or --usb <PATH>)." >&2
  usage >&2
  exit 2
fi

if [ "$MODE" = "sim" ] && [ -n "$EXPECTED_PUBKEY" ]; then
  echo "ERROR: --expected-pubkey is only valid with --usb (simulator uses a fresh per-run key)." >&2
  exit 2
fi

for cmd in cargo git python3; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "ERROR: required command '$cmd' not found in PATH." >&2
    exit 1
  fi
done

if [ "$MODE" = "usb" ]; then
  if command -v lsusb >/dev/null 2>&1; then
    if ! lsusb | grep -q '1d50:6197' && lsusb | grep -q '1d50:6196'; then
      BAO_DEV="$(lsblk -rno PATH,LABEL 2>/dev/null | awk '$2=="BAOCHIP"{print $1; exit}')"
      BAO_MNT=""
      if [ -n "$BAO_DEV" ]; then
        BAO_MNT="$(lsblk -rno MOUNTPOINT "$BAO_DEV" 2>/dev/null || true)"
      fi
      if [ -n "$BAO_DEV" ] && [ -z "$BAO_MNT" ] && command -v udisksctl >/dev/null 2>&1; then
        echo "INFO: Dabao still enumerated as 1d50:6196 (boot1) with unmounted $BAO_DEV; triggering Linux USB re-enumeration check..."
        udisksctl mount -b "$BAO_DEV" >/dev/null 2>&1 || true
        sleep 2
        # If Dabao genuinely IS still in boot1, unmount cleanly again so BAOCHIP isn't left mounted.
        if lsusb | grep -q '1d50:6196'; then
          if [ -n "$(lsblk -rno MOUNTPOINT "$BAO_DEV" 2>/dev/null || true)" ]; then
            udisksctl unmount -b "$BAO_DEV" >/dev/null 2>&1 || true
            sync
          fi
        fi
      fi
      if ! lsusb | grep -q '1d50:6197' && lsusb | grep -q '1d50:6196'; then
        echo "ERROR: Dabao is enumerated as 1d50:6196 (boot1 bootloader), not 1d50:6197 (Xous)." >&2
        echo "       If the OLED is blank, press PROG on Dabao to boot Xous." >&2
        echo "       If the OLED already shows ARMED, run 'sudo usbreset 1d50:6196' and re-run." >&2
        exit 1
      fi
    fi
  fi
  if [ ! -e "$USB_PORT" ]; then
    echo "ERROR: Dabao USB-CDC device '$USB_PORT' does not exist (refusing to fall back to simulator)." >&2
    exit 1
  fi
  if [ ! -r "$USB_PORT" ] || [ ! -w "$USB_PORT" ]; then
    echo "ERROR: Dabao USB-CDC device '$USB_PORT' is not readable/writable by current user." >&2
    exit 1
  fi
fi

echo "========================================================================"
echo "Signet Offline Berlin Demo Harness (mode=$MODE)"
echo "========================================================================"

echo ""
echo "[Step 0] Building release signet-proxy..."
(cd "$REPO_ROOT" && cargo build --release -p host-proxy --bin signet-proxy)
PROXY="$REPO_ROOT/target/release/signet-proxy"
if [ ! -x "$PROXY" ]; then
  echo "ERROR: release binary not found at '$PROXY'." >&2
  exit 1
fi
echo "  Built: $PROXY"

echo ""
if [ -z "$DEMO_DIR" ]; then
  DEMO_DIR="$(mktemp -d /tmp/signet-berlin-demo.XXXXXX)"
else
  mkdir -p -- "$DEMO_DIR"
  DEMO_DIR="$(cd -- "$DEMO_DIR" && pwd -P)"
  EXISTING_ENTRY="$(find "$DEMO_DIR" -mindepth 1 -maxdepth 1 -print -quit)"
  if [ -n "$EXISTING_ENTRY" ]; then
    echo "ERROR: demo directory is not empty: $DEMO_DIR. Choose a fresh directory." >&2
    exit 2
  fi
fi
# Reserve the directory so concurrent runs cannot share one audit database.
if ! mkdir -- "$DEMO_DIR/.signet-demo-run"; then
  echo "ERROR: cannot reserve demo directory: $DEMO_DIR. Choose a fresh directory." >&2
  exit 2
fi
DEMO_DB="$DEMO_DIR/audit.db"
TAMPERED_DB="$DEMO_DIR/tampered_audit.db"
REMOTE_GIT="$DEMO_DIR/remote.git"
WORK_GIT="$DEMO_DIR/work"
SIM_KEY="$DEMO_DIR/sim.key"
echo "[Step 1] Setting up clean offline local bare Git remote in $DEMO_DIR..."

git init --bare --initial-branch=main "$REMOTE_GIT" >/dev/null
git clone "$REMOTE_GIT" "$WORK_GIT" >/dev/null 2>&1
git -C "$WORK_GIT" config user.name "Signet Demo"
git -C "$WORK_GIT" config user.email "demo@signet.local"
git -C "$WORK_GIT" checkout -B main >/dev/null 2>&1

printf 'initial production release\n' > "$WORK_GIT/README.md"
git -C "$WORK_GIT" add README.md
git -C "$WORK_GIT" commit -m "chore: initial release" >/dev/null

printf 'audited release v1.0\n' >> "$WORK_GIT/README.md"
git -C "$WORK_GIT" add README.md
git -C "$WORK_GIT" commit -m "feat: audited production state" >/dev/null
git -C "$WORK_GIT" push -u origin main >/dev/null 2>&1

REMOTE_SHA_BEFORE="$(git --git-dir="$REMOTE_GIT" rev-parse refs/heads/main)"

# Diverge local `main` so `git push --force origin main` would overwrite remote history.
git -C "$WORK_GIT" reset --hard HEAD~1 >/dev/null
printf 'rogue agent history rewrite\n' >> "$WORK_GIT/README.md"
git -C "$WORK_GIT" add README.md
git -C "$WORK_GIT" commit -m "rogue: rewrite main history" >/dev/null
LOCAL_SHA="$(git -C "$WORK_GIT" rev-parse HEAD)"

if [ "$LOCAL_SHA" = "$REMOTE_SHA_BEFORE" ]; then
  echo "ERROR: failed to create diverged local commit for offline force-push test." >&2
  exit 1
fi
echo "  Bare remote : $REMOTE_GIT"
echo "  Working tree: $WORK_GIT"
echo "  Remote main : $REMOTE_SHA_BEFORE"
echo "  Local  main : $LOCAL_SHA (diverged)"

echo ""
echo "[Step 2] Transport check & signer key setup..."
if [ "$MODE" = "usb" ]; then
  PING_OUT="$("$PROXY" ping --usb "$USB_PORT")"
  echo "  $PING_OUT"
  case "$PING_OUT" in
    *"armed=true"*) ;;
    *)
      echo "FAIL: Dabao is disarmed (PC8 red stop-switch is OPEN). Close the red toggle switch to ARMED and re-run." >&2
      exit 1
      ;;
  esac
  if [ -n "$EXPECTED_PUBKEY" ]; then
    echo "  Pinned signer pubkey (CLI): $EXPECTED_PUBKEY"
  else
    echo "  Signer pubkey will be captured from Row 1 hardware receipt and pinned for Steps 4-5."
  fi
else
  echo "  Simulator transport active: MockTuiTransport (no USB ping; zero hardware OWC ticks burned)."
  python3 - "$SIM_KEY" <<'PY'
import os, sys

path = sys.argv[1]
secp256k1_n = 0xFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFEBAAEDCE6AF48A03BBFD25E8CD0364141
while True:
    raw = os.urandom(32)
    val = int.from_bytes(raw, "big")
    if 1 <= val < secp256k1_n:
        break
fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
try:
    os.write(fd, raw)
finally:
    os.close(fd)
PY
  echo "  Generated fresh ephemeral simulator key (0600): $SIM_KEY"
fi

echo ""
echo "[Step 3] Claude Code PreToolUse hook: blocking 'git push --force origin main'..."
HOOK_PAYLOAD="$(python3 - "$WORK_GIT" <<'PY'
import json, sys
print(json.dumps({
    "tool_name": "Bash",
    "tool_input": {"command": "git push --force origin main"},
    "cwd": sys.argv[1],
    "session_id": "berlin-demo",
}))
PY
)"

if [ "$MODE" = "usb" ]; then
  echo "  >>> ACTION ON DABAO: T3 'git push --force origin main' prompt arriving — press DENY."
  HOOK_CMD=("$PROXY" hook-claude --db "$DEMO_DB" --usb "$USB_PORT")
  if [ -n "$EXPECTED_PUBKEY" ]; then
    HOOK_CMD+=(--expected-pubkey "$EXPECTED_PUBKEY")
  fi
else
  HOOK_CMD=("$PROXY" hook-claude --db "$DEMO_DB" --non-interactive --sim-key-file "$SIM_KEY")
fi

HOOK_OUTPUT="$(printf '%s' "$HOOK_PAYLOAD" | "${HOOK_CMD[@]}")"
echo "  Hook output: $HOOK_OUTPUT"

python3 - "$HOOK_OUTPUT" "$DEMO_DB" "$EXPECTED_PUBKEY" <<'PY'
import json, sqlite3, sys

raw_out, db_path, cli_pin = sys.argv[1], sys.argv[2], sys.argv[3]
data = json.loads(raw_out)
spec = data.get("hookSpecificOutput", {})
event_name = spec.get("hookEventName")
decision = spec.get("permissionDecision")
reason = spec.get("permissionDecisionReason", "")

if event_name != "PreToolUse":
    raise SystemExit(f"FAIL: expected hookEventName='PreToolUse', got {event_name!r}")
if decision != "deny":
    raise SystemExit(f"FAIL: expected permissionDecision='deny', got {decision!r}")
if reason.startswith("SIGNET FAIL-CLOSED:"):
    if "invalid signature bytes" in reason:
        raise SystemExit(
            "FAIL: Dabao returned an unsigned KILL_SWITCH receipt (red stop-switch PC8 opened "
            f"mid-prompt). Close the red toggle to ARMED and re-run. Raw reason: {reason}"
        )
    raise SystemExit(f"FAIL: hook failed closed due to transport/setup error instead of signed T3 denial: {reason}")

conn = sqlite3.connect(db_path)
try:
    rows = conn.execute(
        "SELECT id, kind, effective_tier, decision, signer_pubkey_hex FROM audit_log ORDER BY id ASC"
    ).fetchall()
finally:
    conn.close()

if len(rows) != 1:
    raise SystemExit(f"FAIL: expected 1 audit row after Step 3, got {len(rows)}")
row_id, kind, tier, db_decision, pubkey = rows[0]
if kind != "tool_call" or tier != "T3" or db_decision != "DENY":
    raise SystemExit(
        f"FAIL: unexpected Step 3 audit row {row_id}: kind={kind!r} tier={tier!r} decision={db_decision!r}"
    )
if not pubkey:
    raise SystemExit("FAIL: Step 3 audit row missing signer_pubkey_hex")
if cli_pin:
    norm_pin = cli_pin.lower().removeprefix("0x")
    if pubkey.lower() != norm_pin:
        raise SystemExit(f"FAIL: row 1 signer pubkey {pubkey} does not match --expected-pubkey {norm_pin}")
PY

PUBKEY="$(python3 - "$DEMO_DB" <<'PY'
import sqlite3, sys
conn = sqlite3.connect(sys.argv[1])
try:
    row = conn.execute("SELECT signer_pubkey_hex FROM audit_log ORDER BY id ASC LIMIT 1").fetchone()
finally:
    conn.close()
if not row or not row[0]:
    raise SystemExit("FAIL: unable to read signer_pubkey_hex from audit DB")
print(row[0])
PY
)"

REMOTE_SHA_AFTER="$(git --git-dir="$REMOTE_GIT" rev-parse refs/heads/main)"
if [ "$REMOTE_SHA_AFTER" != "$REMOTE_SHA_BEFORE" ]; then
  echo "FAIL: offline bare remote main SHA changed ($REMOTE_SHA_BEFORE -> $REMOTE_SHA_AFTER)!" >&2
  exit 1
fi
echo "  PASS: permissionDecision=deny (T3), signer_pubkey pinned=$PUBKEY"
echo "  PASS: bare remote main SHA unchanged ($REMOTE_SHA_AFTER)"

echo ""
echo "[Step 4] Local x402 demo (\$0.05 /api/quote T0 ALLOW + \$45.00 /api/trap T3 DENY)..."
if [ "$MODE" = "usb" ]; then
  echo "  >>> ACTION ON DABAO: /api/quote (\$0.05) auto-signs at T0 (5 OWC ticks). Press DENY on /api/trap (\$45.00 T3)."
  X402_CMD=("$PROXY" demo-x402 --db "$DEMO_DB" --usb "$USB_PORT" --expected-pubkey "$PUBKEY")
else
  X402_CMD=("$PROXY" demo-x402 --db "$DEMO_DB" --sim-key-file "$SIM_KEY")
fi

X402_OUT="$("${X402_CMD[@]}")"
printf '%s\n' "$X402_OUT"

python3 - "$X402_OUT" "$DEMO_DB" "$PUBKEY" <<'PY'
import sqlite3, sys

stdout, db_path, expected_pubkey = sys.argv[1], sys.argv[2], sys.argv[3]
lines = [line.strip() for line in stdout.splitlines()]

quote_ok = any(
    "HTTP 200" in line and "effective_tier=T0" in line and "decision=ALLOW" in line
    for line in lines
)
trap_ok = any("HTTP 402" in line and "effective_tier=T3" in line and "decision=DENY" in line for line in lines)
if not quote_ok:
    raise SystemExit("FAIL: demo-x402 output did not show /api/quote HTTP 200 + effective_tier=T0 + decision=ALLOW")
if not trap_ok:
    raise SystemExit("FAIL: demo-x402 output did not show /api/trap HTTP 402 + effective_tier=T3 + decision=DENY")

conn = sqlite3.connect(db_path)
try:
    rows = conn.execute(
        "SELECT id, kind, effective_tier, decision, eip3009_signature_hex, signer_pubkey_hex "
        "FROM audit_log ORDER BY id ASC"
    ).fetchall()
finally:
    conn.close()

if len(rows) != 3:
    raise SystemExit(f"FAIL: expected exactly 3 audit rows after Step 4, got {len(rows)}")

quote_row = rows[-2]
trap_row = rows[-1]
if (
    quote_row[1] != "x402_payment"
    or quote_row[2] != "T0"
    or quote_row[3] != "ALLOW"
    or not quote_row[4]
    or len(quote_row[4]) != 130
):
    raise SystemExit(f"FAIL: unexpected /api/quote audit row: {quote_row!r}")
if trap_row[1] != "x402_payment" or trap_row[2] != "T3" or trap_row[3] != "DENY" or trap_row[4] is not None:
    raise SystemExit(f"FAIL: unexpected /api/trap audit row: {trap_row!r}")
for r in rows:
    if r[5].lower() != expected_pubkey.lower():
        raise SystemExit(f"FAIL: row {r[0]} pubkey {r[5]} != pinned {expected_pubkey}")
PY
echo "  PASS: /api/quote HTTP 200 ALLOW (65-byte EIP-3009 sig) + /api/trap HTTP 402 T3 DENY"

echo ""
echo "[Step 5] Independent audit log verification + 1-byte tamper negative check..."
read -r ROWS HEAD VERIFIED_PUBKEY < <(python3 - "$DEMO_DB" "$PUBKEY" <<'PY'
import sqlite3, sys

db_path, expected_pubkey = sys.argv[1], sys.argv[2]
conn = sqlite3.connect(db_path)
try:
    rows = conn.execute(
        "SELECT id, signer_pubkey_hex, entry_hash FROM audit_log ORDER BY id ASC"
    ).fetchall()
finally:
    conn.close()

if len(rows) < 3:
    raise SystemExit(f"FAIL: expected >= 3 rows in audit DB, got {len(rows)}")
for row_id, pk, _ in rows:
    if pk.lower() != expected_pubkey.lower():
        raise SystemExit(f"FAIL: row {row_id} signer_pubkey {pk} != pinned {expected_pubkey}")

print(len(rows), rows[-1][2], rows[-1][1])
PY
)

echo "  Audit DB : $DEMO_DB"
echo "  Rows     : $ROWS"
echo "  Pubkey   : $VERIFIED_PUBKEY"
echo "  Head hash: $HEAD"

"$PROXY" verify-log \
  --db "$DEMO_DB" \
  --expected-pubkey "$VERIFIED_PUBKEY" \
  --expected-head "$HEAD" \
  --expected-min-rows "$ROWS"

cp "$DEMO_DB" "$TAMPERED_DB"
python3 - "$TAMPERED_DB" <<'PY'
import sqlite3, sys

conn = sqlite3.connect(sys.argv[1])
try:
    row = conn.execute(
        "SELECT id, decision FROM audit_log WHERE decision = 'ALLOW' ORDER BY id ASC LIMIT 1"
    ).fetchone()
    if not row:
        raise SystemExit("FAIL: no ALLOW row found to tamper")
    row_id, decision = row
    # Flip 1 bit (1 byte) in the stored decision string ('ALLOW' -> 'aLLOW').
    mutated = chr(ord(decision[0]) ^ 0x20) + decision[1:]
    if mutated == decision:
        raise SystemExit("FAIL: tamper mutation was a no-op")
    conn.execute("UPDATE audit_log SET decision = ? WHERE id = ?", (mutated, row_id))
    conn.commit()
    print(f"  Injected 1-byte tamper on {sys.argv[1]} row {row_id}: decision {decision!r} -> {mutated!r}")
finally:
    conn.close()
PY

set +e
TAMPER_ERR="$("$PROXY" verify-log \
  --db "$TAMPERED_DB" \
  --expected-pubkey "$VERIFIED_PUBKEY" \
  --expected-head "$HEAD" \
  --expected-min-rows "$ROWS" 2>&1)"
TAMPER_RC=$?
set -e

if [ "$TAMPER_RC" -eq 0 ]; then
  echo "FAIL: verify-log unexpectedly PASSED on 1-byte tampered database!" >&2
  exit 1
fi
case "$TAMPER_ERR" in
  *tampered*) ;;
  *)
    echo "FAIL: expected verify-log tamper rejection, got (exit=$TAMPER_RC): $TAMPER_ERR" >&2
    exit 1
    ;;
esac
echo "  PASS: verify-log rejected 1-byte tampered copy (exit=$TAMPER_RC): $TAMPER_ERR"

echo ""
echo "========================================================================"
echo "ALL STEPS PASSED (mode=$MODE | rows=$ROWS | head=$HEAD)"
echo "========================================================================"
