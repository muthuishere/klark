#!/usr/bin/env bash
# Build the five npm tarballs for a klark release: the four platform packages
# (@muthuishere/klark-<os>-<cpu>, each carrying the release binary) and "klark".
#
#   scripts/npm_pack_klark.sh <version> [--from-dir DIR] [--out DIR]
#
# Downloads klark-{macos,linux}-{aarch64,x86_64} (+ .sha256) of tag v<version> with gh, or
# takes them from DIR; verifies every sha256; fills npm/ at that version; runs npm pack.
# Prints the tarball paths, platform packages first ("klark" last: publish in that order).
# Does not publish anything.
set -euo pipefail

usage() { echo "usage: $0 <version> [--from-dir DIR] [--out DIR]" >&2; exit 2; }
[ $# -ge 1 ] || usage
VERSION="${1#v}"; shift
FROM_DIR=""; OUT=""
while [ $# -gt 0 ]; do
  case "$1" in
    --from-dir) FROM_DIR="${2:?}"; shift 2 ;;
    --out) OUT="${2:?}"; shift 2 ;;
    *) usage ;;
  esac
done

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
OUT="${OUT:-$ROOT/npm-dist/$VERSION}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"
REPO="${GITHUB_REPOSITORY:-muthuishere/klark}"

# asset | npm suffix | npm os | npm cpu
TARGETS="klark-macos-aarch64|darwin-arm64|darwin|arm64
klark-macos-x86_64|darwin-x64|darwin|x64
klark-linux-aarch64|linux-arm64|linux|arm64
klark-linux-x86_64|linux-x64|linux|x64"

SRC="$WORK/assets"; mkdir -p "$SRC"
if [ -n "$FROM_DIR" ]; then
  for t in $TARGETS; do a="${t%%|*}"; cp "$FROM_DIR/$a" "$FROM_DIR/$a.sha256" "$SRC/"; done
else
  for t in $TARGETS; do
    a="${t%%|*}"
    gh release download "v$VERSION" --repo "$REPO" --dir "$SRC" --pattern "$a" --pattern "$a.sha256"
  done
fi

sha_of() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
for t in $TARGETS; do
  a="${t%%|*}"
  want="$(cut -d' ' -f1 < "$SRC/$a.sha256")"
  got="$(sha_of "$SRC/$a")"
  [ -n "$want" ] && [ "$want" = "$got" ] || { echo "sha256 mismatch for $a: want '$want' got '$got'" >&2; exit 1; }
done

TARBALLS=()
for t in $TARGETS; do
  IFS='|' read -r a suffix os cpu <<<"$t"
  d="$WORK/pkg-$suffix"
  mkdir -p "$d/bin"
  cp "$SRC/$a" "$d/bin/klark"; chmod 755 "$d/bin/klark"
  node -e '
    const fs = require("fs");
    const [tpl, dir, suffix, os, cpu, version] = process.argv.slice(1);
    const fill = (s) => s.replace(/__SUFFIX__/g, suffix).replace(/__OS__/g, os).replace(/__CPU__/g, cpu).replace(/__VERSION__/g, version);
    const pkg = JSON.parse(fill(fs.readFileSync(tpl + "/package.json", "utf8")));
    // The Linux release binaries are built on ubuntu runners (glibc), not musl.
    if (os === "linux") pkg.libc = ["glibc"];
    fs.writeFileSync(dir + "/package.json", JSON.stringify(pkg, null, 2) + "\n");
    fs.writeFileSync(dir + "/README.md", fill(fs.readFileSync(tpl + "/README.md", "utf8")));
  ' "$ROOT/npm/platform" "$d" "$suffix" "$os" "$cpu" "$VERSION"
  TARBALLS+=("$(cd "$d" && npm pack --silent --pack-destination "$OUT" | tail -n1)")
done

m="$WORK/pkg-klark"
mkdir -p "$m"
cp -R "$ROOT/npm/main/." "$m/"
sed -i.bak "s/__VERSION__/$VERSION/g" "$m/package.json" && rm -f "$m/package.json.bak"
grep -q __VERSION__ "$m/package.json" && { echo "unfilled placeholder in main package.json" >&2; exit 1; }
chmod 755 "$m/bin/klark"
TARBALLS+=("$(cd "$m" && npm pack --silent --pack-destination "$OUT" | tail -n1)")

for f in "${TARBALLS[@]}"; do echo "$OUT/$f"; done
