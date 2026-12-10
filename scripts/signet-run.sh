#!/usr/bin/env bash
set -euo pipefail

# The Rust CLI validates options and loads live configuration on the host.
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$repo_dir"
if [[ -x ./target/release/signet-proxy ]]; then
    exec ./target/release/signet-proxy sandbox "$@"
fi
exec cargo run --offline --locked --quiet -p host-proxy --bin signet-proxy -- sandbox "$@"
