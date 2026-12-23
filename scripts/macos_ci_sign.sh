#!/usr/bin/env bash
# Signs and notarizes macOS klark binaries on a machine without the certificate in
# its keychain (the release workflow): imports it into a throwaway keychain, runs
# scripts/macos_sign.sh, then scripts/macos_verify.sh, and removes everything again.
#
# Usage: scripts/macos_ci_sign.sh <binary>...
# Environment (GitHub Actions secrets, pushed with `sec push`; docs/macos-permissions.md):
#   KLARK_SIGN_P12_BASE64        Developer ID Application certificate + key, a base64 .p12
#   KLARK_SIGN_P12_PASSWORD      its password
#   KLARK_NOTARY_ISSUER_ID, KLARK_NOTARY_KEY_ID, KLARK_NOTARY_KEY_P8_BASE64
#                                App Store Connect API key for notarytool
set -euo pipefail

[[ $# -ge 1 ]] || { echo "usage: $0 <binary>..." >&2; exit 2; }
missing=""
for name in KLARK_SIGN_P12_BASE64 KLARK_SIGN_P12_PASSWORD \
  KLARK_NOTARY_ISSUER_ID KLARK_NOTARY_KEY_ID KLARK_NOTARY_KEY_P8_BASE64; do
  [[ -n "${!name:-}" ]] || missing="$missing $name"
done
if [[ -n "$missing" ]]; then
  # An unsigned release drops every user's macOS grants, so stop instead.
  echo "::error title=macOS signing::missing secrets:$missing (docs/macos-permissions.md, Release signing)" >&2
  exit 1
fi

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
umask 077
work="$(mktemp -d)"
keychain="$work/klark-signing.keychain-db"
cleanup() {
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

keychain_password="$(openssl rand -hex 24)"
security create-keychain -p "$keychain_password" "$keychain"
security set-keychain-settings -t 3600 -u "$keychain"
security unlock-keychain -p "$keychain_password" "$keychain"
# codesign finds the certificate's intermediate only through the search list, so add the
# keychain in front of what is there; delete-keychain takes it off again.
search_list=("$keychain")
while IFS= read -r entry; do
  entry="${entry#"${entry%%[![:space:]]*}"}"
  entry="${entry#\"}"
  [[ -z "$entry" ]] || search_list+=("${entry%\"}")
done < <(security list-keychains -d user)
security list-keychains -d user -s "${search_list[@]}"

printf %s "$KLARK_SIGN_P12_BASE64" | base64 -D >"$work/cert.p12"
security import "$work/cert.p12" -k "$keychain" -f pkcs12 \
  -P "$KLARK_SIGN_P12_PASSWORD" -T /usr/bin/codesign >/dev/null
rm -f "$work/cert.p12"
# Lets codesign use the key without a dialog.
security set-key-partition-list -S apple-tool:,apple: -s -k "$keychain_password" "$keychain" >/dev/null

printf %s "$KLARK_NOTARY_KEY_P8_BASE64" | base64 -D >"$work/notary.p8"

KLARK_SIGN_KEYCHAIN="$keychain" KLARK_NOTARY_KEY_FILE="$work/notary.p8" \
  "$here/macos_sign.sh" "$@"
"$here/macos_verify.sh" "$@"
