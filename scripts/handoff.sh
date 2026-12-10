#!/usr/bin/env bash
# Write a local handoff for a fresh agent or a chat without repo access.
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
branch="$(git rev-parse --abbrev-ref HEAD)"
revision="$(git rev-parse --short HEAD)"
changes="$(git status --porcelain)"
tree_state="clean"
if [[ -n "$changes" ]]; then
  tree_state="has local changes"
fi

handoff_tmp="$(mktemp .handoff.XXXXXX)"
trap 'rm -f -- "$handoff_tmp"' EXIT
{
  cat <<MARKDOWN
# Signet handoff

Checkout: \`$branch\` at \`$revision\` ($tree_state).

See [agent rules](AGENTS.md) for hardware safety and [the lab log](docs/LAB_LOG.md) for exact evidence.

MARKDOWN
  # Resolve local document links, including nested docs paths, from the repository root.
  sed -E '1d; s@\]\((([[:alnum:]_-]+/)*[[:alnum:]_-]+\.(md|txt))([#)])@](docs/\1\4@g; s@\]\(\.\./@](@g' docs/CONTEXT.md
  printf '\n## Recent commits\n\n```text\n'
  git log -5 --format='%h %s'
  printf '```\n'
} > "$handoff_tmp"
mv -fT -- "$handoff_tmp" HANDOFF.md
printf 'Wrote HANDOFF.md\n'
