#!/usr/bin/env bash
# Re-render the saved real transcripts (mock/real/raw/*.transcript.json, written by real-dump.sh) with the current Go
# rendering code: Go only, a few seconds. Use it after changing hub-go/chat; then reload the page.
#   scripts/real-render.sh [name ...]      (no names = all)
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
hubgo=$(cd "$here/../.." && pwd)
out="$here/../mock/real"
tmp=$(mktemp -d); trap 'rm -rf "$tmp"' EXIT
(cd "$hubgo" && go build -o "$tmp/chatdump" ./cmd/chatdump)
if [ $# -gt 0 ]; then names=("$@"); else names=(); for f in "$out"/raw/*.transcript.json; do b=$(basename "$f"); names+=("${b%.transcript.json}"); done; fi
for name in "${names[@]}"; do
  "$tmp/chatdump" -machine real -pane "$name" "$out/raw/$name.transcript.json" > "$out/$name.json"
  echo "$out/$name.json"
done
