# ADR 0018: the hub's built-in account has any username, and sessions carry a version

- Status: accepted (2026-12-29). Builds on ADR 0014 (Go and React hub).

## Context
The hub had one built-in account called `admin`, and several places matched that name. People want to sign in
with their own username and change their password. Sessions are signed cookies with no server state, so a
changed password left every other session valid for up to 12 h.

## Decision
- The built-in account is the users row with `source = 'builtin'`. Its current name and `admin` are reserved.
- `users.session_ver` is copied into the cookie and compared on every request. A password change sets a new
  random value and reissues the caller's cookie. Migrated rows hold 0 and old cookies carry none, so they stay
  valid across the upgrade.
- A password from `KLARKHUB_ADMIN_PASSWORD` (or `HUB_ADMIN_PASSWORD`) wins on every start, so the settings page
  refuses to change it.
- `klark hub serve` creates the account with `klarkhub seed`, a separate step, so the running hub never holds
  the first password.
- A forgotten password is reset on the hub's own machine: `klarkhub reset-password` writes the new hash and session
  version. It is another process, so open streams also recheck their sign-in every 5 s.
- A local account that is not an admin cannot rename itself while others sign in from a directory or provider,
  so it cannot take their name.
- A rename moves the columns that decide ownership; message and upload history keep the old name.

## Consequences
- Each request with a stored account reads its row. Open event streams recheck when a session is revoked.
- LDAP and OIDC sessions have no row and cannot be ended early.
- Going back to an older klarkhub after renaming the account creates a second `admin` with the default password
  unless `HUB_ADMIN_PASSWORD` is set.
