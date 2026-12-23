#!/bin/sh
# Linker for macOS targets (.cargo/config.toml). Links with cc as usual, then
# signs the klark binary with the Developer ID under the fixed identifier
# com.muthuishere.klark, the identity releases carry.
#
# Why: macOS keys privacy permissions (Full Disk Access, folder prompts) to a
# binary's identity. The linker's ad-hoc signature is named after a hash that
# changes every build, so every debug or local build showed up as another
# "klark" in System Settings and asked again. Signed here, every build (debug,
# release, tests) is the same app to macOS: one switch covers them all.
#
# Release binaries are stripped here, not by cargo, whose strip runs after the
# linker and would replace this signature (.cargo/config.toml sets strip=none).
#
# Not signed when no signing identity is in the keychain (CI, other machines) or
# with KLARK_DEV_SIGN=0. With an identity, a failed signature fails the build:
# cargo hides a linker's warnings, and the build would be a new app to macOS.
# Only binaries carrying klark's embedded Info.plist (build.rs) are touched.
set -e
cc "$@"

out=""
prev=""
for arg in "$@"; do
  [ "$prev" = "-o" ] && out="$arg"
  prev="$arg"
done
[ -n "$out" ] && [ -f "$out" ] || exit 0
launchctl plist __TEXT,__info_plist "$out" 2>/dev/null | grep -q '"com.muthuishere.klark"' || exit 0

# What cargo's default for release builds (strip = "debuginfo") does.
case "$out" in
  */release/*) strip -S "$out" 2>/dev/null ;;
esac

[ "${KLARK_DEV_SIGN:-1}" = 0 ] && exit 0
identity="${KLARK_SIGN_IDENTITY:-Developer ID Application}"
security find-identity -v -p codesigning 2>/dev/null | grep -qF "$identity" || exit 0
if ! err=$(codesign --force --timestamp=none --identifier com.muthuishere.klark --sign "$identity" "$out" 2>&1); then
  echo "error: macos_link.sh: could not sign $out with \"$identity\": $err" >&2
  echo "error: KLARK_DEV_SIGN=0 builds without signing; macOS then treats the build as a new app" >&2
  exit 1
fi
