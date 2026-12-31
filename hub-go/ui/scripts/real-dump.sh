#!/usr/bin/env bash
# Dump real agent sessions as ChatPayload JSON for the mock hub (npm run dev:mock), so the chat view can be judged on real data.
#   scripts/real-dump.sh [-n LIMIT] [-b CURSOR] <name>=<pane-id> ...      e.g. claude-long=w6:p7 opencode=wJN:p3
#   scripts/real-dump.sh [-n LIMIT] [-b CURSOR] <name>=<claude|devin|opencode|agy>:<session id | claude .jsonl path>
#       a session straight from its store (no live pane needed); -b = only items before that cursor (older page)
# Writes mock/real/<name>.json (gitignored: private). Pipeline: klark transcript --json -> hub-go/cmd/chatdump (the hub's own
# Feed code) -> file. Re-run after changing Go rendering, then reload the page. Read-only against agents and stores.
# Env: KLARK_BIN (default klark), KLARK_SESSION (passed as --session when set).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
hubgo=$(cd "$here/../.." && pwd)
root=$(cd "$hubgo/.." && pwd)
out="$here/../mock/real"
limit=300
before=
while [ "${1:-}" = "-n" ] || [ "${1:-}" = "-b" ]; do
  if [ "$1" = "-n" ]; then limit=$2; else before=$2; fi
  shift 2
done
mkdir -p "$out/raw"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
(cd "$hubgo" && go build -o "$tmp/chatdump" ./cmd/chatdump)
klark=${KLARK_BIN:-klark}
sess=(); [ -n "${KLARK_SESSION:-}" ] && sess=(--session "$KLARK_SESSION")
for spec in "$@"; do
  name=${spec%%=*}; src=${spec#*=}
  if [[ $src == claude:* || $src == devin:* || $src == opencode:* || $src == agy:* ]]; then
    (cd "$root" && KLARK_DUMP_KIND=${src%%:*} KLARK_DUMP_SRC=${src#*:} KLARK_DUMP_OUT="$tmp/t.json" KLARK_DUMP_LIMIT=$limit \
      KLARK_DUMP_BEFORE=$before cargo test --quiet dump_real_session -- --ignored >/dev/null 2>&1) || { echo "dump failed: $spec" >&2; continue; }
  else
    "$klark" "${sess[@]}" transcript --pane "$src" --limit "$limit" ${before:+--before "$before"} --json > "$tmp/t.json"
  fi
  cp "$tmp/t.json" "$out/raw/$name.transcript.json" # what the machine returned; scripts/real-render.sh re-renders from it
  "$tmp/chatdump" -machine real -pane "$name" "$tmp/t.json" > "$out/$name.json"
  echo "$out/$name.json"
done
