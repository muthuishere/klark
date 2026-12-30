---
title: First sign-in and users
description: The built-in account, your settings, the mock directory, groups, and who may see and type.
---

## Sign in

- **A hub made by `klark hub serve`:** `klark hub open` signs you in. The username is your OS username (or
  what you set, see [Run the hub](/hub/run/)); `klark hub creds` copies the password.
- **A container or binary hub:** sign in with `KLARKHUB_ADMIN_USER` / `KLARKHUB_ADMIN_PASSWORD`; with neither set
  it is `admin` / `adminadmin`. `HUB_ADMIN_PASSWORD` is the older name of `KLARKHUB_ADMIN_PASSWORD`.

Then pick how everyone else signs in at **`/admin/directory`**.

The built-in account always exists, works in every sign-in mode, and sees and drives every machine. Its
username and `admin` are reserved and never sent to the directory.

## Account settings

Open **Account settings** in the account menu (`/settings/account`) to change your username, display name
and password.

- A new username or password needs your current password. A password is at least 8 characters.
- A password change signs out every other session of your account. This one stays signed in.
- With a directory, ADFS or an OIDC provider configured, only an administrator account can change its own
  username.
- Forgot the password of a `klark hub serve` hub? Run `klark hub creds --reset` on its machine.
- Past messages keep the name they were sent under.
- When `KLARKHUB_ADMIN_PASSWORD` is set for the hub it wins on every start, so the page does not change that
  password: change the variable and restart.
- Accounts from `HUB_USERS`, LDAP or an identity provider are read-only here; the page says where they are
  managed.

## Sign-in modes

| mode | who checks passwords | when it is used |
|---|---|---|
| `local` | the built-in account, `HUB_USERS`, and accounts an admin creates at `/admin/users` | the default when no LDAP host is set |
| `ldap` | your LDAP or Active Directory, by binding as the user | the default when `HUB_LDAP_HOST` is set |
| `mockldap` | demo users kept in `hub.db`, hashed | only if you set `HUB_AUTH_MODE=mockldap` |

Local accounts sign in in every mode. An admin can switch the mode at
`/admin/directory`; it takes effect on the next sign-in, with no restart.
ADFS or another OpenID Connect provider can be added as a sign-in button
(`HUB_OIDC_*`, see `hub-go/API.md`).

## Users

An admin manages accounts at **`/admin/users`**: add a user, reset a password,
delete a user. `HUB_USERS` adds accounts from configuration:
`alice=<bcrypt or sha256:hex>[:admin]`, hashed with `klarkhub hash-password`.
Take an account out of the list and restart the hub to delete it.

The mock directory (`mockldap`, opt-in) seeds `user1`/`user1pass` and
`user2`/`user2pass`; `HUB_MOCK_USERS` seeds others. Use it for trials only.

## Who sees and who types

| setting | default | effect |
|---|---|---|
| `HUB_LDAP_ALLOWED_GROUPS` | empty (anyone) | only members of these groups may sign in |
| `HUB_LDAP_ADMIN_GROUP` | empty | members are admins and see every machine |

Per-machine access groups are not available yet in the current hub.

Sign-in failures are rate limited per user and per address.

## Tokens for the CLI

The CLI token page is not available yet in the current hub.
