#!/bin/sh
# usage: ./start.sh <klarkhub binary>     starts an isolated hub (:17480), two made-up machines and the delay proxy
# (:17481 adds 75 ms each way, :17482 adds none). ./start.sh stop ends them.
set -e
here=$(cd "$(dirname "$0")" && pwd)
W=${WORK:-${TMPDIR:-/tmp}/klark-hubperf}; W=${W%/}
mkdir -p "$W/home"
for f in hub fake proxy; do [ -f "$W/$f.pid" ] && kill "$(cat "$W/$f.pid")" 2>/dev/null || true; rm -f "$W/$f.pid"; done
[ "$1" = stop ] && exit 0
sleep 0.5; rm -rf "$W/data"; mkdir -p "$W/data"
S1=$(printf %s synthetic-token-one | shasum -a 256 | cut -d' ' -f1); S2=$(printf %s synthetic-token-two | shasum -a 256 | cut -d' ' -f1); S3=$(printf %s synthetic-token-three | shasum -a 256 | cut -d' ' -f1)
env -i PATH="$PATH" HOME="$W/home" HUB_ADDR=127.0.0.1:17480 HUB_DATA_DIR="$W/data" HUB_ADMIN_PASSWORD=example-pass HUB_MACHINES="studio=$S1,build-box=$S2${OLD:+,old-laptop=$S3}" "$1" > "$W/hub.log" 2>&1 &
echo $! > "$W/hub.pid"; sleep 1
node "$here/fake.mjs" > "$W/fake.log" 2>&1 & echo $! > "$W/fake.pid"
node "$here/proxy.mjs" > "$W/proxy.log" 2>&1 & echo $! > "$W/proxy.pid"
sleep 1
