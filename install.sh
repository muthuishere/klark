#!/bin/sh
# Install a prebuilt klark binary (no Rust or Zig needed).
#   curl -fsSL https://raw.githubusercontent.com/muthuishere/klark/master/install.sh | sh
# Options (environment):
#   KLARK_VERSION      release tag to install, e.g. v0.12.3 (default: latest)
#   KLARK_INSTALL_DIR  where to put the binary (default: ~/.local/bin)
set -eu

repo="muthuishere/klark"
dir="${KLARK_INSTALL_DIR:-$HOME/.local/bin}"

case "$(uname -s)" in
  Linux)  os=linux ;;
  Darwin) os=macos ;;
  *) echo "klark: unsupported OS $(uname -s); build from source (see README)" >&2; exit 1 ;;
esac
case "$(uname -m)" in
  x86_64|amd64)  arch=x86_64 ;;
  arm64|aarch64) arch=aarch64 ;;
  *) echo "klark: unsupported architecture $(uname -m)" >&2; exit 1 ;;
esac
name="klark-$os-$arch"

if [ -n "${KLARK_VERSION:-}" ]; then
  base="https://github.com/$repo/releases/download/$KLARK_VERSION"
else
  base="https://github.com/$repo/releases/latest/download"
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "==> downloading $name"
curl -fsSL --retry 3 -o "$tmp/$name" "$base/$name"
curl -fsSL --retry 3 -o "$tmp/$name.sha256" "$base/$name.sha256"

echo "==> verifying checksum"
want="$(awk '{print $1}' "$tmp/$name.sha256")"
if command -v sha256sum >/dev/null 2>&1; then
  got="$(sha256sum "$tmp/$name" | awk '{print $1}')"
else
  got="$(shasum -a 256 "$tmp/$name" | awk '{print $1}')"
fi
[ "$want" = "$got" ] || { echo "klark: checksum mismatch (wanted $want, got $got)" >&2; exit 1; }

mkdir -p "$dir"
install -m 0755 "$tmp/$name" "$dir/klark"
echo "==> installed $dir/klark"
case ":$PATH:" in
  *":$dir:"*) ;;
  *) echo "    add $dir to your PATH to run 'klark'" ;;
esac
