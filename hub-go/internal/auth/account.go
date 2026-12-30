package auth

import (
	"errors"
	"fmt"
	"log"
	"os"
	"path/filepath"
	"regexp"
	"strings"

	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

// BuiltinUserFile holds the built-in account's current name (no secret), so that `klark hub`
// can say who signs in after a rename.
const BuiltinUserFile = "builtin-user"

// Builtin is the built-in account, found by its source and never by its name. A hub whose
// HUB_USERS took over that name before any built-in existed has only the named row.
func (s *Service) Builtin() (store.User, error) {
	u, err := s.Store.BuiltinUser()
	if !errors.Is(err, store.ErrNotFound) {
		return u, err
	}
	u, err = s.Store.User(s.adminName())
	if err == nil && !(u.Admin && u.Source == "env") {
		return store.User{}, store.ErrNotFound
	}
	return u, err
}

// adminName is the name a built-in account gets when it is first created.
func (s *Service) adminName() string {
	if s.Cfg.AdminUser != "" {
		return s.Cfg.AdminUser
	}
	return AdminName
}

// Reserved says whether a name belongs to the built-in account: its current name, and "admin".
// No directory, OIDC or newly made account may use it.
func (s *Service) Reserved(name string) bool {
	if strings.EqualFold(name, AdminName) {
		return true
	}
	u, err := s.Store.BuiltinUser()
	return err == nil && strings.EqualFold(u.Name, name)
}

// ExternalSignIn says whether people can also sign in from somewhere else: a directory, ADFS
// (the mock counts) or an OIDC provider. Read on each request: the directory can change without a restart.
func (s *Service) ExternalSignIn() bool {
	return s.DirectoryMode() != "local" || s.adfsEnabled() || len(s.Cfg.OIDCProviders) > 0
}

// PasswordLock is why this account's password cannot be changed here because an environment
// variable sets it on every start, or "".
func (s *Service) PasswordLock(u store.User) string {
	if v := s.PasswordVar(); v != "" && u.Source == "builtin" && !s.envUser(u.Name) {
		return v + " sets this password on every start: change it there"
	}
	return ""
}

// envUser says whether HUB_USERS defines this account.
func (s *Service) envUser(name string) bool {
	for _, u := range s.Cfg.Users {
		if strings.EqualFold(u.Name, name) {
			return true
		}
	}
	return false
}

// PasswordVar is the environment variable that sets the built-in account's password on every
// start, or "" when none does.
func (s *Service) PasswordVar() string {
	if s.Cfg.AdminPassword == "" {
		return ""
	}
	if s.Cfg.AdminPasswordVar != "" {
		return s.Cfg.AdminPasswordVar
	}
	return config.EnvAdminPasswordOld
}

// seedBuiltin creates the built-in account when there is none, and applies the environment's
// password to it. A password that already matches is left alone, so sessions survive a restart.
func (s *Service) seedBuiltin() error {
	pw, forced := s.Cfg.AdminPassword, s.Cfg.AdminPassword != ""
	if !forced {
		pw = DefaultAdminPassword
	}
	if s.Cfg.AdminPasswordBoth {
		log.Printf("auth: %s and %s are both set; %s wins", config.EnvAdminPassword, config.EnvAdminPasswordOld, config.EnvAdminPassword)
	}
	cur, err := s.Store.BuiltinUser()
	switch {
	case err == nil:
		if !forced || s.envUser(cur.Name) || VerifyPassword(cur.Hash, pw) {
			return nil
		}
		h, err := HashPassword(pw)
		if err != nil {
			return fmt.Errorf("%s: %w", s.PasswordVar(), err)
		}
		if err := s.Store.SetPassword(cur.Name, h); err != nil {
			return err
		}
		return s.Store.BumpSessions(cur.Name)
	case !errors.Is(err, store.ErrNotFound):
		return err
	}
	name := s.adminName()
	old, err := s.Store.User(name)
	exists := err == nil
	if err != nil && !errors.Is(err, store.ErrNotFound) {
		return err
	}
	if exists && !forced {
		return nil
	}
	h, err := HashPassword(pw)
	if err != nil {
		return fmt.Errorf("%s: %w", s.PasswordVar(), err)
	}
	display := name
	if strings.EqualFold(name, AdminName) {
		display = "Administrator"
	}
	if err := s.Store.UpsertUser(store.User{Name: name, DisplayName: display, Hash: h, Admin: true, Source: "builtin"}); err != nil {
		return err
	}
	if exists {
		if err := s.Store.BumpSessions(old.Name); err != nil {
			return err
		}
	}
	if !forced {
		log.Printf("auth: the built-in account %q has the default password; set %s or change it at /settings/account", name, config.EnvAdminPassword)
	}
	return nil
}

// NoteBuiltin writes the built-in account's name into the data folder.
func (s *Service) NoteBuiltin() {
	u, err := s.Builtin()
	if err != nil || s.Cfg.DataDir == "" {
		return
	}
	if err := os.WriteFile(filepath.Join(s.Cfg.DataDir, BuiltinUserFile), []byte(u.Name+"\n"), 0o600); err != nil {
		log.Printf("auth: could not note the built-in account's name: %v", err)
	}
}

var usernameRE = regexp.MustCompile(config.UsernamePattern)

// ValidUsername says whether an account may be given this name.
func ValidUsername(name string) bool { return usernameRE.MatchString(name) }

// ---- revocation ---------------------------------------------------------------

// Revoked is closed at the next time some account's sessions end; long-lived streams
// then check their own request again.
func (s *Service) Revoked() <-chan struct{} {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.revoked == nil {
		s.revoked = make(chan struct{})
	}
	return s.revoked
}

// NotifyRevoked wakes everything waiting on Revoked.
func (s *Service) NotifyRevoked() {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.revoked != nil {
		close(s.revoked)
		s.revoked = nil
	}
}
