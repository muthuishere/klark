package app

import (
	"context"
	"net/http"
	"strings"
	"testing"
	"time"

	"github.com/muthuishere/klark/hub-go/internal/auth"
	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

func addUser(t *testing.T, admin *client, name, password string) {
	t.Helper()
	if r, b := admin.do("POST", "/api/admin/users", map[string]any{"username": name, "password": password}); r.StatusCode != 200 {
		t.Fatalf("add %s: %d %s", name, r.StatusCode, b)
	}
}

// A local account that is not an admin may rename itself only while nobody signs in from elsewhere.
func TestRenameRefusedWithExternalSignIn(t *testing.T) {
	cases := map[string]func(*config.Config){
		"ldap":          func(c *config.Config) { c.Directory.Mode = "ldap" },
		"mockldap":      func(c *config.Config) { c.Directory.Mode = "mockldap" },
		"mock adfs":     func(c *config.Config) { c.MockADFS = true },
		"oidc provider": func(c *config.Config) { c.OIDCProviders = []config.OIDCProvider{{ID: "corp", Name: "Corp"}} },
	}
	for name, mod := range cases {
		t.Run(name, func(t *testing.T) {
			_, ts := newApp(t, mod)
			admin, kim := newClient(t, ts.URL), newClient(t, ts.URL)
			admin.login("admin", "adminadmin")
			addUser(t, admin, "kim", "kim-password")
			kim.login("kim", "kim-password")
			if _, b := kim.do("GET", "/api/account", nil); !strings.Contains(string(b), `"usernameFixed":"your username is fixed on this hub, because people also sign in through a directory or single sign-on"`) {
				t.Fatalf("%s", b)
			}
			for _, n := range []string{"boss", "Kim"} {
				// refused before the password is looked at
				if code, b := kim.account(map[string]any{"username": n, "currentPassword": "wrong-password"}); code != 409 || !strings.Contains(b, "username is fixed on this hub") {
					t.Fatalf("rename to %s: %d %s", n, code, b)
				}
			}
			if code, b := kim.account(map[string]any{"username": "kim", "displayName": "Kim K", "newPassword": "kim-password-2", "currentPassword": "kim-password"}); code != 200 {
				t.Fatalf("name and password still change: %d %s", code, b)
			}
			if code, b := admin.account(map[string]any{"username": "paul", "currentPassword": "adminadmin"}); code != 200 {
				t.Fatalf("an admin renames: %d %s", code, b)
			}
		})
	}
}

func TestRenameGuardFollowsTheDirectoryAtRequestTime(t *testing.T) {
	_, ts := newApp(t, nil)
	admin, kim := newClient(t, ts.URL), newClient(t, ts.URL)
	admin.login("admin", "adminadmin")
	addUser(t, admin, "kim", "kim-password")
	kim.login("kim", "kim-password")
	if _, b := kim.do("GET", "/api/account", nil); strings.Contains(string(b), "usernameFixed") {
		t.Fatalf("local only: %s", b)
	}
	if r, b := admin.do("PUT", "/api/admin/directory", map[string]any{"mode": "ldap", "host": "ldap.invalid", "userDnTemplate": "uid={0},dc=example"}); r.StatusCode != 200 {
		t.Fatalf("directory: %d %s", r.StatusCode, b)
	}
	if code, b := kim.account(map[string]any{"username": "kimber", "currentPassword": "kim-password"}); code != 409 {
		t.Fatalf("after the switch to ldap: %d %s", code, b)
	}
}

func TestAdminUsersRefusesAPasswordTheEnvironmentSets(t *testing.T) {
	_, ts := newApp(t, func(c *config.Config) {
		c.AdminPassword, c.AdminPasswordVar = "env-password-1", "KLARKHUB_ADMIN_PASSWORD"
	})
	c := newClient(t, ts.URL)
	c.login("admin", "env-password-1")
	r, b := c.do("POST", "/api/admin/users", map[string]any{"username": "Admin", "password": "another-password", "admin": true})
	if r.StatusCode != 409 || !strings.Contains(string(b), "KLARKHUB_ADMIN_PASSWORD sets this password on every start: change it there") {
		t.Fatalf("%d %s", r.StatusCode, b)
	}
	if r, b := c.do("POST", "/api/admin/users", map[string]any{"username": "admin", "displayName": "Boss", "admin": true}); r.StatusCode != 200 {
		t.Fatalf("other fields still save: %d %s", r.StatusCode, b)
	}
	if _, b := c.do("GET", "/api/admin/users", nil); !strings.Contains(string(b), `"passwordVar":"KLARKHUB_ADMIN_PASSWORD"`) {
		t.Fatalf("%s", b)
	}
	c.login("admin", "env-password-1")
}

// `klarkhub reset-password` is another process: it writes the database under a running hub.
func TestPasswordResetByAnotherProcessClosesStreams(t *testing.T) {
	old := sessionRecheck
	sessionRecheck = 100 * time.Millisecond
	t.Cleanup(func() { sessionRecheck = old })
	a, ts := newApp(t, nil)
	c := newClient(t, ts.URL)
	c.login("admin", "adminadmin")
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, "GET", ts.URL+"/api/machines/mac/events", nil)
	r, err := c.hc.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Body.Close()
	buf := make([]byte, 512)
	if _, err := r.Body.Read(buf); err != nil {
		t.Fatal(err)
	}

	other, err := store.Open(a.Cfg.DataDir)
	if err != nil {
		t.Fatal(err)
	}
	defer other.Close()
	u, err := other.BuiltinUser()
	if err != nil {
		t.Fatal(err)
	}
	u.Hash, _ = auth.HashPassword("reset-password-1")
	if err := other.UpdateAccount(u.Name, u, true); err != nil {
		t.Fatal(err)
	}
	for {
		if _, err := r.Body.Read(buf); err != nil {
			break
		}
	}
	if ctx.Err() != nil {
		t.Fatal("the stream stayed open")
	}
	if code, _ := c.me(); code != 401 {
		t.Fatalf("old session: %d", code)
	}
	c.login("admin", "reset-password-1")
}

// Forgetting a password means wrong tries first; they must not lock out the new one.
func TestPasswordResetIsNotLockedOutByEarlierWrongTries(t *testing.T) {
	a, ts := newApp(t, nil)
	try := func(pw string) int {
		r, _ := newClient(t, ts.URL).do("POST", "/api/auth/login", map[string]any{"username": "admin", "password": pw})
		return r.StatusCode
	}
	for range 5 {
		try("wrong-password")
	}
	if code := try("adminadmin"); code != 429 {
		t.Fatalf("not limited: %d", code)
	}
	u, _ := a.Store.BuiltinUser()
	u.Hash, _ = auth.HashPassword("reset-password-1")
	if err := a.Store.UpdateAccount(u.Name, u, true); err != nil {
		t.Fatal(err)
	}
	if code := try("reset-password-1"); code != 200 {
		t.Fatalf("after a reset: %d", code)
	}
}
