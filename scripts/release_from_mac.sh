#!/usr/bin/env bash
# Finish a klark release on this Mac when GitHub has no free macOS machine: build, sign and
# notarize the two macOS binaries here, take every other file from the tag's klark.yml run, and
# publish the GitHub release. Run it after scripts/release.sh, once that run's other jobs are done.
#
# Usage: scripts/release_from_mac.sh <version, e.g. 0.15.1> [--dry-run]
#   --dry-run   build and check everything, but leave the run alone and publish nothing
#
# It stops at the first problem. The release stays a draft until every file is uploaded, so
# `klark update` never sees half of one. Needs gh, cargo, zig, the Developer ID certificate and
# the notarization key (scripts/macos_sign.sh).
set -euo pipefail

V=${1:-}
DRY=
case "${2:-}" in "") ;; --dry-run) DRY=1 ;; *) echo "unknown option: $2" >&2; exit 2 ;; esac
[[ $V =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage: $0 <X.Y.Z> [--dry-run]" >&2; exit 2; }
[[ "$(uname -s)" == Darwin ]] || { echo "macOS only" >&2; exit 2; }
G=${KLARK_REPO:-muthuishere/klark}
TAG="v$V"
die() { echo "release_from_mac: $*" >&2; exit 1; }
step() { echo "== $*"; }

# Every file a release has; one missing or extra stops the release.
FILES="$(printf '%s\n' latest.json \
  klark-{linux,macos}-{aarch64,x86_64}{,.sha256} \
  klark-windows-x86_64{.exe,.sha256,.zip,.zip.sha256} \
  klarkhub-{darwin,linux}-{arm64,x64}.gz{,.sha256} klarkhub-windows-x64.exe.gz{,.sha256} | LC_ALL=C sort)"

release_exists() { gh release view "$TAG" -R "$G" >/dev/null 2>&1; }
gh auth status >/dev/null 2>&1 || die "gh is not signed in"
if release_exists; then
  [[ -n $DRY ]] || die "$TAG already has a GitHub release (or a draft): look at it first"
fi

step "the run for $TAG"
RUN="$(gh run list -R "$G" --workflow klark.yml --branch "$TAG" --event push -L 1 --json databaseId --jq '.[0].databaseId // empty')"
[[ -n $RUN ]] || die "no klark.yml run for $TAG"
jobs="$(gh run view "$RUN" -R "$G" --json jobs --jq '.jobs[] | "\(.name)=\(.conclusion)"')"
for job in test windows-binary hub-image hub-binaries klark-linux-x86_64 klark-linux-aarch64; do
  grep -Eq "(^|[ (])$job\)?=success$" <<<"$jobs" || die "job $job of run $RUN has not succeeded (yet)"
done
echo "run $RUN: the other files are ready"

W="$(mktemp -d)"
trap 'rm -rf "$W"' EXIT
SRC="$W/src" DIST="$W/dist"
mkdir "$DIST"

step "a clean copy of $TAG"
git clone -q -c advice.detachedHead=false --branch "$TAG" "https://github.com/$G.git" "$SRC" 2>/dev/null || die "cannot clone $TAG"
want() { sed -nE "s/^  $1: *([0-9.]+).*/\1/p" "$SRC/.github/workflows/klark.yml"; }
rust="$(want RUST_TOOLCHAIN_VERSION)" zig="$(want ZIG_VERSION)"
[[ -n $rust && "$(cd "$SRC" && rustc --version)" == "rustc $rust "* ]] || die "releases are built with Rust $rust"
[[ -n $zig && "$(zig version)" == "$zig" ]] || die "releases are built with Zig $zig"

step "build"
# Setting RUSTFLAGS replaces the ones in .cargo/config.toml, so strip=none is repeated here.
export RUSTFLAGS="-Cstrip=none --remap-path-prefix=$SRC=/klark --remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$HOME/.rustup=/rustup"
export CARGO_TARGET_DIR="$W/target"
for pair in aarch64-apple-darwin:klark-macos-aarch64 x86_64-apple-darwin:klark-macos-x86_64; do
  target=${pair%%:*} name=${pair##*:}
  (cd "$SRC" && cargo build --release --locked --quiet --target "$target")
  cp "$CARGO_TARGET_DIR/$target/release/klark" "$DIST/$name"
done

step "sign and notarize"
MACS=("$DIST/klark-macos-aarch64" "$DIST/klark-macos-x86_64")
"$SRC/scripts/macos_sign.sh" "${MACS[@]}"
"$SRC/scripts/macos_verify.sh" "${MACS[@]}"
for bin in "${MACS[@]}"; do
  strings -a "$bin" >"$W/strings"
  if grep -qF "$HOME/" "$W/strings"; then die "$(basename "$bin") holds paths of this Mac"; fi
  (cd "$DIST" && shasum -a 256 "$(basename "$bin")" >"$(basename "$bin").sha256")
done
[[ "$("$DIST/klark-macos-$(uname -m | sed s/arm64/aarch64/)" --version)" == "klark $V" ]] || die "the binary does not report $V"

step "the other files"
for n in klark-linux-x86_64 klark-linux-aarch64 klark-windows-x86_64 klarkhub-assets; do
  gh run download "$RUN" -R "$G" -n "$n" -D "$W/art/$n"
  cp "$W/art/$n"/* "$DIST/"
done
(cd "$SRC" && python3 -I scripts/make_update_manifest.py --tag "$TAG" --dist "$DIST" --out "$DIST/latest.json")
(cd "$DIST" && for s in *.sha256; do shasum -a 256 -c "$s"; done)
same_files() { diff <(echo "$FILES") <(LC_ALL=C sort) >&2 || die "$1: the list of files is not right (< missing, > extra)"; }
(cd "$DIST" && printf '%s\n' *) | same_files "$DIST"

if [[ -n $DRY ]]; then
  echo "dry run: $(wc -l <<<"$FILES" | tr -d ' ') files are ready for $TAG; nothing was published"
  exit 0
fi

step "publish"
# Stop the run first, or its own release job could publish at the same time.
gh run cancel "$RUN" -R "$G" >/dev/null 2>&1 || true
for _ in $(seq 1 60); do
  state="$(gh run view "$RUN" -R "$G" --json status --jq .status)"
  [[ $state == completed ]] && break
  sleep 5
done
[[ $state == completed ]] || die "run $RUN did not stop; nothing was published"
if release_exists; then die "the run published $TAG in the meantime"; fi
gh release create "$TAG" "$DIST"/* -R "$G" --verify-tag --draft --title "klark $TAG" --generate-notes
gh release view "$TAG" -R "$G" --json assets --jq '.assets[].name' | same_files "the draft of $TAG (not published)"
gh release edit "$TAG" -R "$G" --draft=false --latest
echo "published: https://github.com/$G/releases/tag/$TAG (latest.json can take a few minutes to show it)"
