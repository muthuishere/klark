package app

import (
	"errors"
	"net/http"
	"strconv"
	"strings"

	"github.com/muthuishere/klark/hub-go/internal/auth"
	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

type accountView struct {
	Username    string `json:"username"`
	DisplayName string `json:"displayName"`
	Source      string `json:"source"` // builtin, local, env, mockldap, ldap, oidc
	Editable    bool   `json:"editable"`
	// ManagedBy says where a read-only account is changed.
	ManagedBy string `json:"managedBy,omitempty"`
	// PasswordVar names the environment variable that sets this password on every start.
	PasswordVar string `json:"passwordVar,omitempty"`
	// UsernameFixed says why the person cannot rename this account themselves.
	UsernameFixed string `json:"usernameFixed,omitempty"`
	MinPassword   int    `json:"minPassword"`
}

const renameRefused = "your username is fixed on this hub, because people also sign in through a directory or single sign-on"

func (a *App) account(u auth.User) accountView {
	v := accountView{Username: u.Name, DisplayName: u.Display, Source: u.Source, MinPassword: config.MinPassword}
	switch u.Source {
	case "builtin", "local":
		v.Editable = true
		for _, e := range a.Cfg.Users {
			if strings.EqualFold(e.Name, u.Name) {
				v.Editable, v.Source = false, "env"
			}
		}
	}
	switch {
	case v.Editable:
		if v.Source == "builtin" {
			v.PasswordVar = a.Auth.PasswordVar()
		}
		// a local name chosen freely could be a directory person's name
		if !u.Admin && a.Auth.ExternalSignIn() {
			v.UsernameFixed = renameRefused
		}
	case v.Source == "env":
		v.ManagedBy = "the hub's HUB_USERS environment variable"
	case v.Source == "ldap":
		v.ManagedBy = "your LDAP directory"
	case v.Source == auth.SourceMock:
		v.ManagedBy = "the mock LDAP directory (an administrator edits it under Users)"
	default:
		v.ManagedBy = "your identity provider"
	}
	return v
}

func (a *App) getAccount(w http.ResponseWriter, r *http.Request) {
	u, _ := auth.FromContext(r.Context())
	jsonOut(w, http.StatusOK, a.account(u))
}

// putAccount changes the signed-in person's own username, display name and password. A wrong
// current password is 403, not 401: the person is signed in.
func (a *App) putAccount(w http.ResponseWriter, r *http.Request) {
	me, _ := auth.FromContext(r.Context())
	var b struct{ Username, DisplayName, CurrentPassword, NewPassword string }
	if !decode(w, r, &b) {
		return
	}
	v := a.account(me)
	if !v.Editable {
		jsonErr(w, http.StatusConflict, "this account is managed by "+v.ManagedBy)
		return
	}
	cur, err := a.Store.User(me.Name)
	if err != nil {
		jsonErr(w, http.StatusInternalServerError, "could not read the account")
		return
	}
	next := cur
	if n := strings.TrimSpace(b.Username); n != "" {
		next.Name = n
	}
	if d := strings.TrimSpace(b.DisplayName); d != "" {
		next.DisplayName = d
	}
	if len(next.DisplayName) > 128 {
		jsonErr(w, http.StatusBadRequest, "the display name is too long")
		return
	}
	renamed := next.Name != cur.Name
	if renamed && v.UsernameFixed != "" {
		jsonErr(w, http.StatusConflict, v.UsernameFixed)
		return
	}
	if renamed && !strings.EqualFold(next.Name, cur.Name) {
		if !auth.ValidUsername(next.Name) {
			jsonErr(w, http.StatusBadRequest, "username: 1-64 letters, digits, '.', '_', '-' or '@', starting with a letter or digit")
			return
		}
		if cur.Source != "builtin" && a.Auth.Reserved(next.Name) {
			jsonErr(w, http.StatusConflict, "that username is taken")
			return
		}
	}
	if b.NewPassword != "" {
		if lock := a.Auth.PasswordLock(cur); lock != "" {
			jsonErr(w, http.StatusConflict, lock)
			return
		}
		if len(b.NewPassword) < config.MinPassword {
			jsonErr(w, http.StatusBadRequest, "password must be at least "+strconv.Itoa(config.MinPassword)+" characters")
			return
		}
		if len(b.NewPassword) > config.MaxPassword {
			jsonErr(w, http.StatusBadRequest, "password must be at most "+strconv.Itoa(config.MaxPassword)+" bytes")
			return
		}
	}
	sensitive := renamed || b.NewPassword != ""
	if sensitive {
		if b.CurrentPassword == "" {
			jsonErr(w, http.StatusBadRequest, "enter your current password")
			return
		}
		ukey, ipkey := auth.LimitKey(cur.Name, cur.SessionVer), a.Auth.IPLimitKey(auth.ClientIP(r))
		for _, k := range []string{ukey, ipkey} {
			if blocked, wait := a.Auth.Limiter.Blocked(k); blocked {
				w.Header().Set("Retry-After", strconv.Itoa(int(wait.Seconds())+1))
				jsonErr(w, http.StatusTooManyRequests, "too many wrong passwords; try again later")
				return
			}
		}
		if !auth.VerifyPassword(cur.Hash, b.CurrentPassword) {
			a.Auth.Limiter.Fail(ukey)
			a.Auth.Limiter.Fail(ipkey)
			jsonErr(w, http.StatusForbidden, "the current password is wrong")
			return
		}
		a.Auth.Limiter.Reset(ukey)
	}
	if b.NewPassword != "" {
		if next.Hash, err = auth.HashPassword(b.NewPassword); err != nil {
			jsonErr(w, http.StatusInternalServerError, "could not store the password")
			return
		}
	}
	switch err := a.Store.UpdateAccount(cur.Name, next, sensitive); {
	case errors.Is(err, store.ErrTaken):
		jsonErr(w, http.StatusConflict, "that username is taken")
		return
	case err != nil:
		jsonErr(w, http.StatusInternalServerError, "could not save the account")
		return
	}
	saved, err := a.Store.User(next.Name)
	if err != nil {
		jsonErr(w, http.StatusInternalServerError, "could not read the account")
		return
	}
	if sensitive {
		if err := a.Auth.StartDBSession(w, r, saved); err != nil {
			jsonErr(w, http.StatusInternalServerError, "saved; sign in again")
			return
		}
		if renamed && saved.Source == "builtin" {
			a.Auth.NoteBuiltin()
		}
		defer a.Auth.NotifyRevoked()
	}
	jsonOut(w, http.StatusOK, a.account(auth.User{Name: saved.Name, Display: saved.DisplayName, Admin: saved.Admin, Source: saved.Source}))
}
