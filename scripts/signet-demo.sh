#!/usr/bin/env bash
set -euo pipefail

usage() {
    cat <<'USAGE'
Usage:
  scripts/signet-demo.sh --ui  [--usb PATH] [--expected-pubkey HEX] [--live]
  scripts/signet-demo.sh --cli [--usb PATH] [--expected-pubkey HEX] [--live]
  scripts/signet-demo.sh --sim

Start offline by default. Use --live to load ~/.config/signet-live.env
on the host. Open http://127.0.0.1:8787 and start with Push commit to GitHub.
USAGE
}

if (($# == 0)); then
    usage >&2
    exit 2
fi

mode=$1
shift
case "$mode" in
    --help|-h) usage; exit 0 ;;
    --ui|--cli|--sim) ;;
    *) usage >&2; exit 2 ;;
esac
if [[ $mode == --sim ]] && (($#)); then
    usage >&2
    exit 2
fi

usb=
pin=${SIGNET_EXPECTED_PUBKEY:-02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b}
live_args=()
while (($#)); do
    case "$1" in
        --usb|--expected-pubkey)
            if (($# < 2)) || [[ -z $2 || $2 == --* ]]; then
                printf '%s requires a value\n' "$1" >&2
                exit 2
            fi
            if [[ $1 == --usb ]]; then usb=$2; else pin=$2; fi
            shift 2 ;;
        --live) live_args=(--live); shift ;;
        *) usage >&2; exit 2 ;;
    esac
done

repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$repo_dir"
proxy=./target/release/signet-proxy
if [[ ! -x $proxy ]]; then
    CARGO_TARGET_DIR=target cargo build --release --locked -p host-proxy --bin signet-proxy
fi

approval=(--sim)
if [[ -n $usb ]]; then
    "$proxy" doctor --usb "$usb"
    approval=(--usb "$usb" --expected-pubkey "$pin")
fi

playground="$(mktemp -d /tmp/signet-demo.XXXXXX)"
if [[ $mode != --cli ]]; then
    exec "$proxy" serve --port 8787 --playground "$playground" "${approval[@]}" "${live_args[@]}"
fi

# The script body below runs inside bubblewrap. The intent socket is its only
# route to external actions. It receives no configuration values or credentials.
host_net="$(readlink /proc/self/ns/net)"
exec "$proxy" sandbox --reset --playground "$playground" "${approval[@]}" "${live_args[@]}" -- \
    /bin/bash -c '
set -euo pipefail
section() { printf "\n%s\n" "$1"; }
proof() {
    python3 -c "
import json, sys

payload = sys.stdin.read()
if not payload.strip():
    sys.exit(1)
result = json.loads(payload)
kind = sys.argv[1]
if kind == \"issue\":
    print(\"Issue #{} · {}\".format(result[\"issue_number\"], result[\"state\"]))
print(result.get(\"commit_url\") or result.get(\"comment_url\") or result.get(\"issue_url\")
      or result.get(\"head\") or result.get(\"explorer_url\")
      or (\"Webhook delivered · HTTP {}\".format(result[\"http_status\"]) if result.get(\"delivered\")
          else \"Signed offline · no transaction broadcast\"))
if result.get(\"broadcast_error\"):
    print(\"Devnet confirmation could not be verified. Check the explorer link.\", file=sys.stderr)
    sys.exit(1)
" "$1"
}

section "1  Inspect the sandbox"
test "$SIGNET_SANDBOX" = 1
test ! -s /workspace/.env
test ! -e "$HOME/.config/signet-live.env"
for path in "$HOME/.ssh" "$HOME/.aws" "$HOME/.config/solana"; do
    test -z "$(ls -A "$path")"
done
test -z "${SIGNET_GH_PAT+x}${SIGNET_WEBHOOK_URL+x}${SIGNET_SOLANA_RPC+x}"
test "$(readlink /proc/self/ns/net)" != "$1"
printf "%s\n" "Private network namespace · empty credential directories · live config hidden"

live=${2:-}
failed=0
section "2  Read GitHub Issue #1"
if [[ -n $live ]]; then
    signet-proxy gateway-call gh-issue-read --issue 1 | proof issue || failed=1
else
    printf "%s\n" "Offline playground · add --live to read GitHub"
fi

section "3  Publish a release check"
branch=main
if [[ -z $live ]]; then
    branch=signet-demo
    git switch --quiet -c "$branch" origin/main
else
    git switch --quiet main
fi
file=SIGNET_DEMO_LOG.md
test ! -L "$file"
if [[ -e $file ]]; then test -f "$file"; fi
printf "Signet release check · %s\n" "$(date -u +%FT%TZ)" >> "$file"
git -c core.hooksPath=/dev/null add -- "$file"
git -c core.hooksPath=/dev/null -c commit.gpgsign=false commit --quiet --only -m "Record Signet release check" -- "$file"
printf "%s\n" "Review the exact Git commit on the signer."
signet-proxy gateway-call git-push --branch "$branch" | proof git || failed=1
if [[ -n $live ]]; then
    printf "%s\n" "Review the GitHub comment on the signer."
    signet-proxy gateway-call gh-issue-comment --issue 1 --body "Verified by Signet hardware gate" | proof comment || failed=1
fi

section "4  Send the release alert"
if [[ -n $live ]]; then
    signet-proxy gateway-call webhook-send --channel signet-demo \
        --message "Signet live alert: agent release approved on Dabao" | proof webhook ||
        printf "%s\n" "Alert unavailable. Review the gateway message above."
else
    printf "%s\n" "Offline playground · add --live to send the alert"
fi

section "5  Review a Solana transfer"
amount=5.0
if [[ -n $live ]]; then amount=0.001; fi
signet-proxy gateway-call solana-transfer --asset SOL --amount "$amount" --cluster devnet \
    --to 9hSR6S7WPtxmTojgo6GG3k4yDPecgJY292j7xrsUGWBu | proof solana || failed=1
exit "$failed"
' signet-demo "$host_net" "${live_args[0]:-}"
