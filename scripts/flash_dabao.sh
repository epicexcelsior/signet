#!/usr/bin/env bash
# Safe build-and-flash helper for CrossBar Dabao (Signet).
#
# Usage:
#   ./scripts/flash_dabao.sh oled-smoke [--full] [--build-only]
#   ./scripts/flash_dabao.sh buttons-piezo-smoke [--full] [--build-only]
#   ./scripts/flash_dabao.sh encoder-switch-smoke [--full] [--build-only]
#   ./scripts/flash_dabao.sh bench-all-smoke [--full] [--build-only]
#   ./scripts/flash_dabao.sh signet [--hw-all | --hw-oled | --bench-armed] (--full | --build-only)
#
# Safety guarantees:
# - Always restores _refs/xous-core/Cargo.toml, Cargo.lock, and removes temporary
#   apps-dabao/ copies and Xous patches on exit (even if build fails).
# - Runs `sync` after every UF2 copy and cleanly unmounts BAOCHIP via `udisksctl`
#   before prompting you to press PROG.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "$0")/.." && pwd)"
XOUS_DIR="$REPO_ROOT/_refs/xous-core"
REL_DIR="$XOUS_DIR/target/riscv32imac-unknown-xous-elf/release"
USB_IRQ_PATCH="$REPO_ROOT/scripts/patches/dabao-usb-irq-mask.patch"
KEYSTORE_ACL_PATCH="$REPO_ROOT/scripts/patches/dabao-keystore-acl.patch"

TARGET="${1:-}"
if [ -z "$TARGET" ] || [ "$TARGET" = "-h" ] || [ "$TARGET" = "--help" ]; then
  sed -n '2,14p' "$0" | sed 's/^# \?//'
  exit 0
fi
shift

FULL_FLASH=0
BUILD_ONLY=0
HW_OLED=0
HW_CONTROLS=0
BENCH_ARMED=0

while [ $# -gt 0 ]; do
  case "$1" in
    --full) FULL_FLASH=1 ;;
    --build-only) BUILD_ONLY=1 ;;
    --hw-all) HW_OLED=1; HW_CONTROLS=1 ;;
    --hw-oled) HW_OLED=1 ;;
    --bench-armed) BENCH_ARMED=1 ;;
    *) echo "Unknown flag: $1" >&2; exit 2 ;;
  esac
  shift
done

# Serialize the temporary source patches and shared artifact directory. Keep
# this descriptor open until EXIT cleanup finishes, including on build errors.
xous_git_dir="$(git -C "$XOUS_DIR" rev-parse --absolute-git-dir)"
exec 9>"$xous_git_dir/signet-build.lock"
if ! flock -n 9; then
  echo 'ERROR: another Dabao build owns the Xous staging area.' >&2
  exit 2
fi

if [ "$TARGET" = signet ] && [ "$BUILD_ONLY" = 0 ] && [ "$FULL_FLASH" = 0 ]; then
  echo 'ERROR: Signet requires --full to keep the verified keystore ACL, kernel PID reservation, and app images together.' >&2
  exit 2
fi

# Cleanup can restore only files that this invocation owns. Refuse concurrent
# tracked work rather than overwriting it when the temporary build exits.
tracked_changes="$(git -C "$XOUS_DIR" status --porcelain --untracked-files=no)"
if [ -n "$tracked_changes" ]; then
  echo 'ERROR: _refs/xous-core has tracked changes. Preserve them before running a detached build.' >&2
  exit 2
fi

TEMP_PKGS=()
USB_IRQ_PATCH_APPLIED=0
KEYSTORE_ACL_PATCH_APPLIED=0
cleanup() {
  local result=$?
  git -C "$XOUS_DIR" restore --worktree -- Cargo.toml Cargo.lock || result=1
  for pkg in "${TEMP_PKGS[@]}"; do
    rm -rf "$XOUS_DIR/apps-dabao/$pkg" || result=1
  done
  if [ "$KEYSTORE_ACL_PATCH_APPLIED" = 1 ]; then
    git -C "$XOUS_DIR" apply --reverse "$KEYSTORE_ACL_PATCH" || result=1
  fi
  if [ "$USB_IRQ_PATCH_APPLIED" = 1 ]; then
    git -C "$XOUS_DIR" apply --reverse "$USB_IRQ_PATCH" || result=1
  fi
  exit "$result"
}
trap cleanup EXIT

stage_pkg() {
  local pkg="$1"
  if [ -e "$XOUS_DIR/apps-dabao/$pkg" ] || [ -L "$XOUS_DIR/apps-dabao/$pkg" ]; then
    echo "ERROR: apps-dabao/$pkg already exists; refusing to overwrite it." >&2
    exit 2
  fi
  TEMP_PKGS+=("$pkg")
  cp -R "$REPO_ROOT/dabao-app/$pkg" "$XOUS_DIR/apps-dabao/$pkg"
  sed -i \
    -e 's|../../_refs/xous-core/|../../|g' \
    -e 's|../../crates/signet-proto|../../../../crates/signet-proto|g' \
    -e 's|../../../bio/quad_encoder/quad_encoder.bin|../../../../../bio/quad_encoder/quad_encoder.bin|g' \
    "$XOUS_DIR/apps-dabao/$pkg/Cargo.toml"
  if [ -d "$XOUS_DIR/apps-dabao/$pkg/src" ]; then
    find "$XOUS_DIR/apps-dabao/$pkg/src" -name '*.rs' -exec sed -i \
      -e 's|\.\./\.\./\.\./bio/quad_encoder/quad_encoder\.bin|../../../../../bio/quad_encoder/quad_encoder.bin|g' {} +
  fi
  python3 - "$XOUS_DIR/Cargo.toml" "$pkg" <<'PY'
import sys
path, pkg = sys.argv[1], sys.argv[2]
entry = f'"apps-dabao/{pkg}"'
txt = open(path).read()
if entry not in txt:
    txt = txt.replace('"apps-dabao/helloworld",', f'"apps-dabao/helloworld",\n    {entry},', 1)
    open(path, "w").write(txt)
PY
}

XTASK_ARGS=(dabao)
APP_FEATURES=()

# Stage all dabao-app packages so sibling #[path = "..."] modules always resolve.
for pkg in signet-ipc signet-oled oled-smoke buttons-piezo-smoke encoder-switch-smoke bench-all-smoke signet-comms signet-vault; do
  stage_pkg "$pkg"
done

case "$TARGET" in
  oled-smoke)
    XTASK_ARGS+=(oled-smoke)
    ;;
  buttons-piezo-smoke)
    XTASK_ARGS+=(buttons-piezo-smoke)
    ;;
  encoder-switch-smoke)
    XTASK_ARGS+=(encoder-switch-smoke)
    ;;
  bench-all-smoke)
    XTASK_ARGS+=(bench-all-smoke)
    ;;
  signet)
    git -C "$XOUS_DIR" apply --check "$USB_IRQ_PATCH" "$KEYSTORE_ACL_PATCH"
    git -C "$XOUS_DIR" apply "$USB_IRQ_PATCH"
    USB_IRQ_PATCH_APPLIED=1
    git -C "$XOUS_DIR" apply "$KEYSTORE_ACL_PATCH"
    KEYSTORE_ACL_PATCH_APPLIED=1
    XTASK_ARGS+=(signet-comms signet-vault)
    [ "$HW_OLED" = 1 ] && APP_FEATURES+=(--app-feature signet-vault/hw-oled)
    [ "$HW_CONTROLS" = 1 ] && APP_FEATURES+=(--app-feature signet-vault/hw-controls)
    [ "$BENCH_ARMED" = 1 ] && APP_FEATURES+=(--app-feature signet-vault/dev-sim-armed)
    ;;
  *)
    echo "Unknown target '$TARGET'. Expected: oled-smoke | buttons-piezo-smoke | encoder-switch-smoke | bench-all-smoke | signet" >&2
    exit 2
    ;;
esac

echo "=== Building Dabao target: $TARGET ==="
(cd "$XOUS_DIR" && cargo +1.100.1 xtask "${XTASK_ARGS[@]}" --no-timestamp "${APP_FEATURES[@]}")
if [ "$TARGET" = signet ]; then
  python3 "$REPO_ROOT/scripts/verify_dabao_images.py" "$REL_DIR"
fi
ls -lh "$REL_DIR/loader.uf2" "$REL_DIR/xous.uf2" "$REL_DIR/apps.uf2"

if [ "$BUILD_ONLY" = 1 ]; then
  echo "=== Build-only complete (skipping USB flash) ==="
  exit 0
fi

DEV="$(lsblk -rno PATH,LABEL | awk '$2=="BAOCHIP"{print $1; exit}')"
if [ -z "$DEV" ]; then
  echo "ERROR: BAOCHIP USB volume not found. Press RESET on Dabao so boot1 mounts BAOCHIP, then re-run." >&2
  exit 1
fi

MNT="$(lsblk -rno MOUNTPOINT "$DEV")"
if [ -z "$MNT" ]; then
  udisksctl mount -b "$DEV"
  MNT="$(lsblk -rno MOUNTPOINT "$DEV")"
fi
echo "=== Flashing to $DEV mounted at $MNT ==="

if [ "$FULL_FLASH" = 1 ]; then
  echo "Copying loader.uf2..."
  cp "$REL_DIR/loader.uf2" "$MNT/"
  sync
  echo "Copying xous.uf2..."
  cp "$REL_DIR/xous.uf2" "$MNT/"
  sync
fi

echo "Copying apps.uf2..."
cp "$REL_DIR/apps.uf2" "$MNT/"
sync

echo "Unmounting $DEV cleanly..."
udisksctl unmount -b "$DEV" || umount "$MNT"
sync

if [ -n "$(lsblk -rno MOUNTPOINT "$DEV")" ]; then
  echo "ERROR: $DEV is still mounted! Do NOT press PROG until unmounted." >&2
  exit 1
fi

echo "=== FLASH COMPLETE & SAFELY UNMOUNTED — Press PROG on Dabao now! ==="
echo "Tip: If OLED boots but 'lsusb' stays on 1d50:6196 (instead of 1d50:6197), run 'sudo usbreset 1d50:6196' or run './scripts/berlin_demo.sh --usb /dev/ttyACM0' (which auto-recovers)."
