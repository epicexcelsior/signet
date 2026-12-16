#!/usr/bin/env bash
set -euo pipefail

usage() {
    cat <<'USAGE'
Usage:
  scripts/signet-demo.sh --ui  [--usb PATH] [--expected-pubkey HEX] [--live] [--kev-url URL | --no-kev] [--arrange-windows]
  scripts/signet-demo.sh --cli [--usb PATH] [--expected-pubkey HEX] [--live] [--arrange-windows]
  scripts/signet-demo.sh --sim [--kev-url URL | --no-kev] [--arrange-windows]

Dashboards reuse or start local Kev at http://127.0.0.1:8009 by default.
Set SIGNET_KEV_DIR to override ../kev. Use --kev-url URL for another service
or --no-kev to skip Kev entirely. The first local run may download weights.
External actions are simulated by default. Use --live to load ~/.config/signet-live.env
on the host. Open http://127.0.0.1:8787 and start with Push commit to GitHub.
--arrange-windows asks before opening and arranging dedicated demo windows.
Supports Hyprland, Sway, X11 (wmctrl), then tmux; otherwise prints manual steps.
USAGE
}

# Only dedicated demo windows are selected; never use the active window selector.
arrange_windows() {
    local answer backend tag browser terminal candidate geometry x y width height half left right attempt
    if [[ ! -t 0 ]]; then
        printf '%s\n' 'Skipping window arrangement.'
        return 0
    fi
    read -r -p 'Arrange demo windows side-by-side now? [y/N] ' answer || answer=
    case "$answer" in
        y|Y|yes|YES) ;;
        *) printf '%s\n' 'Skipping window arrangement.'; return 0 ;;
    esac
    if [[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]] && command -v hyprctl >/dev/null; then
        backend=hyprland
    elif [[ -n ${SWAYSOCK:-} ]] && command -v swaymsg >/dev/null; then
        backend=sway
    elif [[ -n ${DISPLAY:-} ]] && command -v wmctrl >/dev/null; then
        backend=x11
    elif [[ -n ${TMUX:-} ]] && command -v tmux >/dev/null; then
        backend=tmux
    else
        manual_arrangement
        return 0
    fi
    if [[ $backend == tmux ]]; then
        command -v xdg-open >/dev/null || return 1
        xdg-open http://127.0.0.1:8787 >/dev/null 2>&1 &
        left=$(tmux new-window -d -P -F '#{pane_id}' -n Signet -c "$repo_dir") || return 1
        tmux send-keys -t "$left" -l 'printf "%s\n" "Mission Control: http://127.0.0.1:8787 (opened in browser)"' || return 1
        tmux send-keys -t "$left" Enter || return 1
        tmux split-window -h -t "$left" -c "$repo_dir" /bin/bash -c "$terminal_ready" signet-terminal "$sandbox_command" || return 1
        printf '%s\n' 'Created Signet tmux window; select it for the sandbox command below.'
        manual_arrangement
        return 0
    fi
    browser=
    for candidate in chromium chromium-browser google-chrome; do
        if command -v "$candidate" >/dev/null; then browser=$candidate; break; fi
    done
    terminal=
    for candidate in foot kitty xterm; do
        if command -v "$candidate" >/dev/null; then terminal=$candidate; break; fi
    done
    if [[ -z $browser || -z $terminal ]]; then
        printf '%s\n' 'Warning: arrangement needs Chromium/Chrome and foot, kitty, or xterm.' >&2
        manual_arrangement
        return 0
    fi
    tag="signet-demo-$$"
    case "$backend" in
        hyprland) geometry=$(hyprctl -j monitors | python3 -c 'import json,sys; m=next(m for m in json.load(sys.stdin) if m["focused"]); print(m["x"],m["y"],int(m["width"]/m["scale"]),int(m["height"]/m["scale"]))') || return 1 ;;
        sway) geometry=$(swaymsg -t get_workspaces -r | python3 -c 'import json,sys; r=next(m for m in json.load(sys.stdin) if m["focused"])["rect"]; print(r["x"],r["y"],r["width"],r["height"])') || return 1 ;;
        x11) geometry=$(wmctrl -d | python3 -c 'import sys; s=next(s for s in sys.stdin if " * " in s).split(); i=s.index("WA:"); print(*s[i+1].split(","),*s[i+2].split("x"))') || return 1 ;;
    esac
    read -r x y width height < <(printf '%s\n' "$geometry")
    [[ $x =~ ^-?[0-9]+$ && $y =~ ^-?[0-9]+$ && $width =~ ^[0-9]+$ && $height =~ ^[0-9]+$ ]] || return 1
    half=$((width / 2))
    # A separate profile prevents Chromium from reusing an unrelated browser window.
    "$browser" --user-data-dir="$playground/browser" --class="$tag" --app=http://127.0.0.1:8787 >/dev/null 2>&1 &
    case "$terminal" in
        foot) foot --app-id="$tag-terminal" --title="$tag-terminal" --working-directory="$repo_dir" /bin/bash -c "$terminal_ready" signet-terminal "$sandbox_command" >/dev/null 2>&1 & ;;
        kitty) kitty --class "$tag-terminal" --title "$tag-terminal" --directory "$repo_dir" /bin/bash -c "$terminal_ready" signet-terminal "$sandbox_command" >/dev/null 2>&1 & ;;
        xterm) xterm -class "$tag-terminal" -title "$tag-terminal" -e /bin/bash -c "$terminal_ready" signet-terminal "$sandbox_command" >/dev/null 2>&1 & ;;
    esac
    # Wait only for our newly launched windows; no global layout changes.
    for ((attempt=0; attempt<30; attempt++)); do
        case "$backend" in
            hyprland) geometry=$(hyprctl -j clients | python3 -c 'import json,sys; t=sys.argv[1]; c=json.load(sys.stdin); print(*(next((w["address"] for w in c if w["class"]==s), "") for s in (t,t+"-terminal")))' "$tag") || return 1 ;;
            sway) geometry=$(swaymsg -t get_tree -r | python3 -c 'import json,sys; t=sys.argv[1]
def walk(n):
 yield n
 for c in n.get("nodes",[])+n.get("floating_nodes",[]): yield from walk(c)
c=list(walk(json.load(sys.stdin))); print(*(next((w["id"] for w in c if w.get("app_id")==s or w.get("window_properties",{}).get("class")==s), "") for s in (t,t+"-terminal")))' "$tag") || return 1 ;;
            x11) geometry=$(wmctrl -lx | python3 -c 'import sys; t=sys.argv[1].lower(); c=[s.split() for s in sys.stdin]; print(*(next((w[0] for w in c if s in w[2].lower().split(".")), "") for s in (t,t+"-terminal")))' "$tag") || return 1 ;;
        esac
        read -r left right < <(printf '%s\n' "$geometry")
        if [[ -n $left && -n $right ]]; then break; fi
        sleep 0.1
    done
    [[ -n $left && -n $right ]] || return 1
    case "$backend" in
        hyprland)
            hyprctl dispatch setfloating "address:$left" && hyprctl dispatch setfloating "address:$right" &&
            hyprctl dispatch resizewindowpixel "exact $half $height,address:$left" &&
            hyprctl dispatch resizewindowpixel "exact $half $height,address:$right" &&
            hyprctl dispatch movewindowpixel "exact $x $y,address:$left" &&
            hyprctl dispatch movewindowpixel "exact $((x + half)) $y,address:$right" || return 1 ;;
        sway)
            swaymsg "[con_id=$left] floating enable, resize set width $half px height $height px, move position $x px $y px" &&
            swaymsg "[con_id=$right] floating enable, resize set width $half px height $height px, move position $((x + half)) px $y px" || return 1 ;;
        x11)
            wmctrl -ir "$left" -b remove,maximized_vert,maximized_horz &&
            wmctrl -ir "$right" -b remove,maximized_vert,maximized_horz &&
            wmctrl -ir "$left" -e "0,$x,$y,$half,$height" &&
            wmctrl -ir "$right" -e "0,$((x + half)),$y,$half,$height" || return 1 ;;
    esac
    manual_arrangement
}

manual_arrangement() {
    printf '\nLeft: open http://127.0.0.1:8787 in your browser.\nRight: open a terminal and run:\n  cd %q\n' "$repo_dir"
    printf '  ./target/release/signet-proxy sandbox --playground %q' "$playground"
    printf ' %q' "${approval[@]}" "${live_args[@]}"
    printf ' -- /bin/bash\n'
    if [[ $mode == --cli ]]; then
        printf '%s\n' 'CLI mode runs the scripted sandbox proof; Mission Control needs a separate --ui server.'
    fi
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
usb=
arrange=false
pin=${SIGNET_EXPECTED_PUBKEY:-02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b}
live_args=()
kev_args=()
kev_url=
no_kev=false
while (($#)); do
    case "$1" in
        --arrange-windows) arrange=true; shift ;;
        --usb|--expected-pubkey)
            if [[ $mode == --sim ]]; then usage >&2; exit 2; fi
            if (($# < 2)) || [[ -z $2 || $2 == --* ]]; then
                printf '%s requires a value\n' "$1" >&2
                exit 2
            fi
            if [[ $1 == --usb ]]; then usb=$2; else pin=$2; fi
            shift 2 ;;
        --live)
            if [[ $mode == --sim ]]; then usage >&2; exit 2; fi
            live_args=(--live); shift ;;
        --no-kev)
            if [[ $mode == --cli || -n $kev_url ]]; then usage >&2; exit 2; fi
            no_kev=true; shift ;;
        --kev-url)
            if [[ $mode == --cli ]] || (($# < 2)) || [[ -z $2 || $2 == --* ]]; then
                printf '%s\n' '--kev-url requires a URL and dashboard mode (--ui or --sim).' >&2
                exit 2
            fi
            if [[ $no_kev == true || -n $kev_url ]]; then usage >&2; exit 2; fi
            kev_url=${2%/}
            # Restrict the probe before curl sees any user-supplied URL.
            if [[ ! $kev_url =~ ^http://(127[.]0[.]0[.]1|localhost):[0-9]+$ &&
                  ! $kev_url =~ ^https://([a-zA-Z0-9.-]+|\[[0-9a-fA-F:]+\])(:[0-9]+)?$ ]]; then
                printf '%s\n' 'Use a loopback HTTP URL with a port or an HTTPS origin without a path.' >&2
                exit 2
            fi
            kev_args=(--kev-url "$kev_url"); shift 2 ;;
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

demo_dir="$(mktemp -d /tmp/signet-demo.XXXXXX)"
playground=$demo_dir
# The proxy requires an empty playground and replaces it on every reset.
if [[ $mode != --cli ]]; then playground=$demo_dir/playground; fi
if [[ $arrange == true ]]; then
    printf -v sandbox_command '%q ' "$proxy" sandbox --playground "$playground" "${approval[@]}" "${live_args[@]}" -- /bin/bash
    # Expand PWD and positional arguments in the new terminal's shell.
    # shellcheck disable=SC2016
    terminal_ready='printf "Ready in %s\nSandbox command:\n  %s\n" "$PWD" "$1"; exec /bin/bash --noprofile --norc -i'
    arrange_windows || printf '%s\n' 'Warning: window arrangement failed; continuing demo startup.' >&2
fi
kev_pid=
proxy_pid=
stop_dashboard() {
    trap '' INT TERM
    if [[ -n $proxy_pid ]]; then
        kill -TERM "$proxy_pid" 2>/dev/null || true
    fi
    if [[ -n $kev_pid ]]; then
        # setsid isolates uv and its Python child from the invoking terminal.
        kill -TERM -- "-$kev_pid" 2>/dev/null || kill -TERM "$kev_pid" 2>/dev/null || true
        for ((i=0; i<20; i++)); do
            kill -0 -- "-$kev_pid" 2>/dev/null || break
            sleep 0.1
        done
        kill -KILL -- "-$kev_pid" 2>/dev/null || true
        wait "$kev_pid" 2>/dev/null || true
    fi
    if [[ -n $proxy_pid ]]; then wait "$proxy_pid" 2>/dev/null || true; fi
}

prepare_kev() {
    local url=${kev_url:-http://127.0.0.1:8009} kev_dir=${SIGNET_KEV_DIR:-"$repo_dir/../kev"}
    if ! command -v curl >/dev/null; then
        printf '%s\n' 'Cannot probe Kev without curl. Skipping automatic startup.' >&2
        return
    fi
    if curl -q -fsS --globoff --noproxy localhost,127.0.0.1 --max-time 1 "$url/v1/models" >/dev/null 2>&1; then
        printf 'Kev already online at %s\n' "$url"
    elif [[ $url != http://127.0.0.1:8009 && $url != http://localhost:8009 ]]; then
        printf '%s\n' 'Configured Kev endpoint unavailable. Mission Control will keep checking.' >&2
    elif [[ ! -d $kev_dir ]] || ! command -v uv >/dev/null || ! command -v setsid >/dev/null; then
        printf '%s\n' 'Skipping Kev startup. Check ../kev or SIGNET_KEV_DIR, uv and setsid.' >&2
        return
    else
        trap stop_dashboard EXIT
        trap 'exit 130' INT
        trap 'exit 143' TERM
        (
            cd -- "$kev_dir" || exit 1
            export OMP_NUM_THREADS=4 MKL_NUM_THREADS=4
            exec setsid uv run --locked --no-dev --extra serve python -m kev.serve \
                --run jaredpalmer/kev-0.8b@v1.0 --device cpu --port 8009
        ) >"$demo_dir/kev.log" 2>&1 &
        kev_pid=$!
        printf 'Kev starting in background on %s (log: %s/kev.log)\n' "$url" "$demo_dir"
    fi
    kev_args=(--kev-url "$url")
}

if [[ $mode != --cli ]]; then
    if [[ $no_kev == false ]]; then prepare_kev; fi
    serve=("$proxy" serve --port 8787 --playground "$playground" "${approval[@]}" "${live_args[@]}" "${kev_args[@]}")
    if [[ -z $kev_pid ]]; then exec "${serve[@]}"; fi
    "${serve[@]}" &
    proxy_pid=$!
    wait "$proxy_pid"
    proxy_pid=
    exit 0
fi

# The script body below runs inside bubblewrap. The intent socket is its only
# route to external actions. It receives no configuration values or credentials.
host_net="$(readlink /proc/self/ns/net)"
# shellcheck disable=SC2016 # Expand the proof only inside the sandbox shell.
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
