#!/usr/bin/env bash
# Checks that macOS klark binaries carry the release identity: identifier
# com.muthuishere.klark, the Developer ID team, the hardened runtime and a secure
# timestamp, and (unless KLARK_NOTARIZE=0) that Apple has notarized them. macOS ties privacy grants to
# this identity, so a release that fails here would drop every user's grants.
#
# Usage: scripts/macos_verify.sh <binary>...
set -euo pipefail

BUNDLE_ID="com.muthuishere.klark"
TEAM_ID="6PQ6534W2R"
# Field 1.2.840.113635.100.6.1.13 marks a Developer ID Application certificate.
REQUIREMENT="identifier \"$BUNDLE_ID\" and anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"$TEAM_ID\""

[[ $# -ge 1 ]] || { echo "usage: $0 <binary>..." >&2; exit 2; }
fail() { echo "$1" >&2; exit 1; }

for bin in "$@"; do
  [[ -f "$bin" ]] || fail "no such file: $bin"
  codesign --verify --strict -R="$REQUIREMENT" "$bin" \
    || fail "$bin: not signed as $BUNDLE_ID by team $TEAM_ID"
  info="$(codesign -dvv "$bin" 2>&1)"
  grep -q 'flags=0x[0-9a-f]*(.*runtime.*)' <<<"$info" || fail "$bin: no hardened runtime"
  grep -q '^Timestamp=' <<<"$info" || fail "$bin: no secure timestamp"
  if [[ "${KLARK_NOTARIZE:-1}" != 0 ]]; then
    codesign --verify --strict --check-notarization -R="notarized" "$bin" \
      || fail "$bin: Apple has no notarization ticket for it"
  fi
  echo "$bin: signed as $BUNDLE_ID by team $TEAM_ID"
done
