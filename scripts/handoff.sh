#!/usr/bin/env bash
# Compiles a compact morning handoff bundle at $REPO_ROOT/HANDOFF.md from
# canonical repository status, overnight report, latest lab log entry, and git history.
#
# Usage:
#   ./scripts/handoff.sh

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT_FILE="$REPO_ROOT/HANDOFF.md"

REPORT_FILE="$REPO_ROOT/docs/OVERNIGHT_REPORT.md"
CONTEXT_FILE="$REPO_ROOT/docs/CONTEXT.md"
LAB_LOG_FILE="$REPO_ROOT/docs/LAB_LOG.md"

for req in "$REPORT_FILE" "$CONTEXT_FILE" "$LAB_LOG_FILE"; do
  if [ ! -f "$req" ]; then
    echo "ERROR: required input file missing: $req" >&2
    exit 1
  fi
done

GENERATED_UTC="$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
GIT_BRANCH="$(git -C "$REPO_ROOT" rev-parse --abbrev-ref HEAD)"
GIT_HEAD="$(git -C "$REPO_ROOT" rev-parse --short HEAD)"
GIT_DIRTY=""
if [ -n "$(git -C "$REPO_ROOT" status --porcelain)" ]; then
  GIT_DIRTY=" (working tree has uncommitted changes)"
fi

rebase_docs_links() {
  python3 -c '
import re, sys

text = open(sys.argv[1], encoding="utf-8").read()
link_re = re.compile(r"(\[[^\]]+\]\()([^)\s]+)(\))")

def rewrite(match):
    prefix, target, suffix = match.groups()
    if target.startswith(("http://", "https://", "mailto:", "#", "/", "docs/")):
        return match.group(0)
    if target.startswith("../"):
        return f"{prefix}{target[3:]}{suffix}"
    return f"{prefix}docs/{target}{suffix}"

sys.stdout.write(link_re.sub(rewrite, text))
' "$1"
}

extract_latest_lab_log() {
  python3 -c '
import re, sys

text = open(sys.argv[1], encoding="utf-8").read()
matches = list(re.finditer(r"^## .+", text, re.M))
if not matches:
    sys.stderr.write(f"ERROR: no ## sections found in {sys.argv[1]}\n")
    sys.exit(1)
latest = text[matches[-1].start():].strip()
if not latest:
    sys.stderr.write(f"ERROR: latest lab log section in {sys.argv[1]} is empty\n")
    sys.exit(1)

link_re = re.compile(r"(\[[^\]]+\]\()([^)\s]+)(\))")
def rewrite(match):
    prefix, target, suffix = match.groups()
    if target.startswith(("http://", "https://", "mailto:", "#", "/", "docs/")):
        return match.group(0)
    if target.startswith("../"):
        return f"{prefix}{target[3:]}{suffix}"
    return f"{prefix}docs/{target}{suffix}"

sys.stdout.write(link_re.sub(rewrite, latest) + "\n")
' "$1"
}

LATEST_LAB_LOG="$(extract_latest_lab_log "$LAB_LOG_FILE")"
if [ -z "$LATEST_LAB_LOG" ]; then
  echo "ERROR: Appendix B (latest LAB_LOG entry) is empty!" >&2
  exit 1
fi

{
  cat <<EOF
# Signet Morning Handoff Bundle

- **Generated (UTC):** \`$GENERATED_UTC\`
- **Branch:** \`$GIT_BRANCH\`
- **HEAD:** \`$GIT_HEAD\`$GIT_DIRTY
- **Regenerate:** \`./scripts/handoff.sh\`

---

EOF

  rebase_docs_links "$REPORT_FILE"

  cat <<'EOF'

---

# Appendix A: Canonical Project Context (`docs/CONTEXT.md`)

EOF
  rebase_docs_links "$CONTEXT_FILE"

  cat <<'EOF'

---

# Appendix B: Latest Lab Log Entry (`docs/LAB_LOG.md`)

EOF
  printf '%s\n' "$LATEST_LAB_LOG"

  cat <<'EOF'

---

# Appendix C: Recent Git History (`git log -n 12 --stat`)

```text
EOF
  git -C "$REPO_ROOT" log -n 12 --stat
  printf '```\n'
} > "$OUT_FILE"

LINE_COUNT="$(wc -l < "$OUT_FILE" | tr -d ' ')"
BYTE_COUNT="$(wc -c < "$OUT_FILE" | tr -d ' ')"
echo "Wrote $OUT_FILE ($LINE_COUNT lines, $BYTE_COUNT bytes)"
