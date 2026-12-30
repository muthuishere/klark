#!/usr/bin/env bash
# ONE TIME, by the owner in their own terminal: put @muthuishere/klark and its five platform packages on npm
# and let .github/workflows/npm.yml publish every later version (npm accepts a trusted publisher
# only for a package that exists). npm asks for the sign-in and the 2FA code itself.
#
# Usage: scripts/npm_first_publish.sh <version> [--yes]     (without --yes: a dry run)
#   <version>  a released version OLDER than the newest one, e.g. 0.15.0. Then, within 2 days, or
#              npm drops the unused trust, publish the newest from CI:
#              gh workflow run npm.yml -R muthuishere/klark -f tag=v<newest>
# Safe to run again: a package that is already on npm is not published twice.
set -euo pipefail

V=${1:-} ACT=
case "${2:-}" in "") ;; --yes) ACT=1 ;; *) echo "unknown option: $2" >&2; exit 2 ;; esac
[[ $V =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "usage: $0 <X.Y.Z> [--yes]" >&2; exit 2; }
cd "$(dirname "${BASH_SOURCE[0]}")/.."
npm trust --help >/dev/null 2>&1 || { echo "this npm has no 'npm trust': npm install -g npm@latest" >&2; exit 1; }

OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT
echo "packing klark $V from its GitHub release"
scripts/npm_pack_klark.sh "$V" --out "$OUT" >"$OUT/list"
[[ $(wc -l <"$OUT/list") -eq 6 ]] || { echo "expected 6 packages" >&2; exit 1; }

if [[ -n $ACT ]]; then npm whoami >/dev/null 2>&1 || npm login; fi
name_of() { tar -xOf "$1" package/package.json | node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).name'; }

# The main package goes first: if npm refuses it, nothing else has been published.
failed=
while read -r tarball <&3; do
  name="$(name_of "$tarball")"
  publish=(npm publish "$tarball" --access public --provenance=false)
  trust=(npm trust github "$name" --file npm.yml --repo muthuishere/klark --env npm --allow-publish --yes)
  if [[ -z $ACT ]]; then
    echo "would publish $name@$V and let npm.yml publish it from now on"
    continue
  fi
  echo "== $name"
  if npm view "$name" version >/dev/null 2>&1; then
    echo "already on npm"
  elif ! "${publish[@]}"; then
    npm view "$name@$V" version --prefer-online >/dev/null 2>&1 || { echo "could not publish $name: stopped" >&2; exit 1; }
  fi
  "${trust[@]}" || failed="$failed $name"
done 3< <(tail -n 1 "$OUT/list"; head -n 5 "$OUT/list")

[[ -n $ACT ]] || { echo "dry run: nothing was published (add --yes)"; exit 0; }
if [[ -n $failed ]]; then
  echo "trust was not set for:$failed" >&2
  echo "Look with 'npm trust list <package>'. If it is there already, all is well; if not, run this again." >&2
  exit 1
fi
echo "done. Now publish the newest version from CI, within 2 days."
