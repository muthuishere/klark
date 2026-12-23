# macOS permissions: asked once, kept across updates

## Why macOS kept asking

- **Each update looked like a new app.** macOS remembers privacy permissions per app
  identity. A klark binary had only the linker's ad-hoc signature, named after a hash
  that changes every build, so every update started over.
- **klark is asked, not the terminal.** The klark server runs outside the terminal app
  (so quitting the terminal does not kill your panes). macOS therefore holds klark
  responsible for everything its panes do: each agent or shell that opens a file in
  Documents, Desktop or Downloads triggered a prompt.

## What klark does now

1. **A built-in identity.** The macOS binary carries an Info.plist (`build.rs`): identifier
   `com.muthuishere.klark`, the name "Klark" in prompts, and the reason for each folder.
2. **A stable signature.** Releases are signed with a Developer ID certificate under that
   identifier, with the hardened runtime, and notarized (`scripts/macos_sign.sh`). macOS
   identifies klark by "identifier + team", which does not change between releases, so a
   permission given once stays.
   It is tied to the binary's path as well: switch on the klark you run.
3. **One install path.** The installer always writes `~/.local/bin/klark` (or `INSTALL_DIR`).
4. **Asked once, at first start.** The server checks for Full Disk Access when it starts.
   Without it, klark says so when you open it; `klark setup permissions` opens
   System Settings at Full Disk Access, shows the binary in Finder to drag into the
   list, and waits until it is switched on. One switch covers every folder prompt.
   `klark setup permissions --never` stops the reminder.

5. **Checked on every new build.** The first start of a new klark binary, release or local
   build, checks Screen Recording, Accessibility and Full Disk Access. If one is missing, klark
   says so once when you open it and points to `klark doctor` (next section), which you can also
   run at any time. `klark setup permissions --never` stops this too.

Linux has no such prompts. Windows has no folder prompts.

**Once, when moving to the first signed release:** macOS sees a new app, because earlier
releases were ad-hoc signed and local builds were signed as `dev.klark.klark`. In System
Settings, remove the old klark entries (select, then **–**) and grant again; `klark doctor`
leads through all three. Later updates keep the grants.

## klark doctor

```sh
klark doctor                # one line when all is good; otherwise opens the fix page
klark doctor --no-browser   # text only
klark doctor --json         # for scripts and agents; exit 0 all good, 1 something missing
```

The page is served on 127.0.0.1 by the command itself, under a random address. It names the
binary to add and has one button per missing permission. The button has klark ask macOS, which
puts klark in the list, and opens that list in System Settings. macOS has no such request for Full
Disk Access: if klark is not in that list, add it with **+**. klark checks again every 2
seconds, and a card turns green when its switch is on. The command ends when everything is on, after 4
minutes without a page load, a button press or a changed switch, or when the check fails 3 times
in a row. Over SSH it prints the text form.

The check runs a short-lived klark that is its own responsible process, so the answer is about
klark wherever you run the command. Outside a klark pane, a plain check would answer for the
terminal app instead.

## Check a binary

```sh
codesign -dv ~/.local/bin/klark      # Identifier=com.muthuishere.klark, TeamIdentifier set
codesign -d -r- ~/.local/bin/klark   # designated requirement: identifier + team
launchctl plist __TEXT,__info_plist ~/.local/bin/klark   # the built-in Info.plist
```

A binary built on a machine without the signing identity is ad-hoc signed: fine for development, but
macOS treats every build as new.

## Release signing

On a `v*` tag, `klark.yml` runs `scripts/macos_ci_sign.sh` on each macOS binary before its
checksum is computed: import the certificate into a throwaway keychain, sign and notarize
(`scripts/macos_sign.sh`), then check the result (`scripts/macos_verify.sh`). Without the secrets
the job fails; it never falls back to an unsigned release. `npm.yml` ships the same files
unchanged, and runs `macos_verify.sh` on them before it publishes klark. For a release from
before signing, run it by hand with `allow_unsigned_macos`.

The certificate is the team's "Developer ID Application" (`applecert`). The five values live in
`sec`, and the repository's owner pushes them to GitHub once:

```sh
sec push KLARK_SIGN_P12_BASE64,KLARK_SIGN_P12_PASSWORD,KLARK_NOTARY_ISSUER_ID,KLARK_NOTARY_KEY_ID,KLARK_NOTARY_KEY_P8_BASE64 gh://muthuishere/klark
```

The same path runs locally on a built binary:

```sh
sec run KLARK_SIGN_P12_BASE64,KLARK_SIGN_P12_PASSWORD,KLARK_NOTARY_ISSUER_ID,KLARK_NOTARY_KEY_ID,KLARK_NOTARY_KEY_P8_BASE64 -- scripts/macos_ci_sign.sh <binary>
```

The current certificate expires on 2027-02-01. Released binaries stay valid, because their
signatures are timestamped, but new releases need a new certificate from then on. A new one from
the same team keeps users' grants.

`scripts/klark.entitlements` keeps the microphone, camera, contacts, calendar, location, photos
and Apple Events available to programs in panes. Without them the hardened runtime denies those
without asking.

## Local builds

Every macOS build is signed at link time as `com.muthuishere.klark` with the Developer ID
in the keychain (`scripts/macos_link.sh`, set as the linker in `.cargo/config.toml`).
Debug, release and test builds therefore share the release's identity, and one Full
Disk Access switch covers them all, with no new "klark" entry per build. The script also strips
release builds, because cargo's own strip would run after it and undo the signature. If the
certificate is there but signing fails, so does the build; `KLARK_DEV_SIGN=0` builds without it.

Without a signing identity (CI, other machines) the build keeps the linker's ad-hoc
signature, as before. `KLARK_DEV_SIGN=0` skips signing; `KLARK_SIGN_IDENTITY` picks
another certificate.

Old "klark" entries left over from ad-hoc builds stay in System Settings until removed
there (select, then **–**): `tccutil` only resets app bundles, not bare binaries.
