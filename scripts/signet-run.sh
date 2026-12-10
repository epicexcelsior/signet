#!/usr/bin/env bash
set -euo pipefail

# All option validation/help lives in the Rust CLI. No personal configuration is used.
repo_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
cd -- "$repo_dir"
exec cargo run --offline --locked --quiet -p host-proxy --bin signet-proxy -- sandbox "$@"
