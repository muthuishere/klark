#!/usr/bin/env bash
# Dump real agent sessions as ChatPayload JSON for the mock hub (npm run dev:mock), so the chat view can be judged on real data.
#   scripts/real-dump.sh [-n LIMIT] <name>=<pane-id> ...        e.g. claude-long=w6:p7 opencode=wJN:p3
#   scripts/real-dump.sh [-n LIMIT] <name>=devin:<session-id>   a Devin session straight from its store (no live pane needed)
# Writes mock/real/<name>.json (gitignored: private). Pipeline: klark transcript --json -> hub-go/cmd/chatdump (the hub's own
# Feed code) -> file. Re-run after changing Go rendering, then reload the page. Read-only against agents and stores.
# Env: KLARK_BIN (default klark), KLARK_SESSION (passed as --session when set).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
hubgo=$(cd "$here/../.." && pwd)
root=$(cd "$hubgo/.." && pwd)
out="$here/../mock/real"
limit=300
if [ "${1:-}" = "-n" ]; then limit=$2; shift 2; fi
mkdir -p "$out"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
(cd "$hubgo" && go build -o "$tmp/chatdump" ./cmd/chatdump)
klark=${KLARK_BIN:-klark}
sess=(); [ -n "${KLARK_SESSION:-}" ] && sess=(--session "$KLARK_SESSION")
for spec in "$@"; do
  name=${spec%%=*}; src=${spec#*=}
  if [[ $src == devin:* ]]; then
    (cd "$root" && KLARK_DEVIN_SESSION=${src#devin:} KLARK_DEVIN_OUT="$tmp/t.json" KLARK_DEVIN_LIMIT=$limit \
      cargo test --quiet dump_real_session -- --ignored >/dev/null)
  else
    "$klark" "${sess[@]}" transcript --pane "$src" --limit "$limit" --json > "$tmp/t.json"
  fi
  "$tmp/chatdump" -machine real -pane "$name" "$tmp/t.json" > "$out/$name.json"
  echo "$out/$name.json"
done
