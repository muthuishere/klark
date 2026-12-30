package app

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/muthuishere/klark/hub-go/internal/auth"
	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

func (c *client) account(body map[string]any) (int, string) {
	c.t.Helper()
	r, b := c.do("PUT", "/api/account", body)
	return r.StatusCode, string(b)
}

func (c *client) me() (int, string) {
	r, b := c.do("GET", "/api/auth/me", nil)
	return r.StatusCode, string(b)
}

func builtins(t *testing.T, a *App) []string {
	t.Helper()
	rows, err := a.Store.Users()
	if err != nil {
		t.Fatal(err)
	}
	var out []string
	for _, u := range rows {
		if u.Source == "builtin" {
			out = append(out, u.Name)
		}
	}
	return out
}

func TestAccountRenameAndPassword(t *testing.T) {
	a, ts := newApp(t, nil)
	here, other := newClient(t, ts.URL), newClient(t, ts.URL)
	here.login("admin", "adminadmin")
	other.login("admin", "adminadmin")
	if _, err := a.Store.AddMachine(store.Machine{Name: "lab", SHA256: "aa", CreatedBy: "admin"}); err != nil {
		t.Fatal(err)
	}

	if code, b := here.account(map[string]any{"username": "paul", "currentPassword": "nope-nope"}); code != 403 {
		t.Fatalf("wrong current password: %d %s", code, b)
	}
	if code, b := here.account(map[string]any{"username": "paul"}); code != 400 {
		t.Fatalf("no current password: %d %s", code, b)
	}
	if code, b := here.account(map[string]any{"username": "pa ul", "currentPassword": "adminadmin"}); code != 400 {
		t.Fatalf("bad username: %d %s", code, b)
	}
	if code, b := here.account(map[string]any{"newPassword": "short", "currentPassword": "adminadmin"}); code != 400 {
		t.Fatalf("short password: %d %s", code, b)
	}
	if r, b := here.do("POST", "/api/admin/users", map[string]any{"username": "Kim", "password": "kim-password"}); r.StatusCode != 200 {
		t.Fatalf("%d %s", r.StatusCode, b)
	}
	if code, b := here.account(map[string]any{"username": "kim", "currentPassword": "adminadmin"}); code != 409 {
		t.Fatalf("taken: %d %s", code, b)
	}
	if code, b := here.account(map[string]any{"displayName": "Paul A"}); code != 200 || !strings.Contains(b, "Paul A") {
		t.Fatalf("display name: %d %s", code, b)
	}

	if code, b := here.account(map[string]any{"username": "paul", "currentPassword": "adminadmin"}); code != 200 || !strings.Contains(b, `"username":"paul"`) {
		t.Fatalf("rename: %d %s", code, b)
	}
	if code, b := here.me(); code != 200 || !strings.Contains(b, `"username":"paul"`) {
		t.Fatalf("the current session continues under the new name: %d %s", code, b)
	}
	if code, _ := other.me(); code != 401 {
		t.Fatalf("other session after a rename: %d", code)
	}
	rows, _ := a.Store.Machines()
	if rows[0].CreatedBy != "paul" {
		t.Fatalf("machine owner not moved: %+v", rows[0])
	}
	name, _ := os.ReadFile(filepath.Join(a.Cfg.DataDir, auth.BuiltinUserFile))
	if string(name) != "paul\n" {
		t.Fatalf("builtin-user = %q", name)
	}

	other.login("paul", "adminadmin")
	if code, b := here.account(map[string]any{"newPassword": "new-password-1", "currentPassword": "adminadmin"}); code != 200 {
		t.Fatalf("password: %d %s", code, b)
	}
	if code, _ := here.me(); code != 200 {
		t.Fatalf("current session after a password change: %d", code)
	}
	if code, _ := other.me(); code != 401 {
		t.Fatalf("other session after a password change: %d", code)
	}
	other.login("paul", "new-password-1")

	// reserved names: nobody else may become "admin" or the built-in name
	for _, n := range []string{"admin", "PAUL"} {
		r, b := here.do("POST", "/api/admin/users", map[string]any{"username": n, "password": "some-password"})
		if n == "admin" && r.StatusCode != 409 {
			t.Fatalf("new user %q: %d %s", n, r.StatusCode, b)
		}
	}
	kim := newClient(t, ts.URL)
	kim.login("kim", "kim-password")
	for _, n := range []string{"admin", "Paul"} {
		if code, b := kim.account(map[string]any{"username": n, "currentPassword": "kim-password"}); code != 409 {
			t.Fatalf("kim as %q: %d %s", n, code, b)
		}
	}
	if code, b := kim.account(map[string]any{"username": "kimber", "currentPassword": "kim-password"}); code != 200 {
		t.Fatalf("a local account renames itself: %d %s", code, b)
	}
	if got := builtins(t, a); len(got) != 1 || got[0] != "paul" {
		t.Fatalf("builtins %v", got)
	}
}

func TestAccountRateLimit(t *testing.T) {
	_, ts := newApp(t, nil)
	c := newClient(t, ts.URL)
	c.login("admin", "adminadmin")
	for i := 0; i < 5; i++ {
		c.account(map[string]any{"newPassword": "new-password-1", "currentPassword": "wrong-wrong"})
	}
	if code, b := c.account(map[string]any{"newPassword": "new-password-1", "currentPassword": "adminadmin"}); code != 429 {
		t.Fatalf("%d %s", code, b)
	}
}

func TestAccountCrossOriginRefused(t *testing.T) {
	_, ts := newApp(t, nil)
	c := newClient(t, ts.URL)
	c.login("admin", "adminadmin")
	req, _ := http.NewRequest("PUT", ts.URL+"/api/account", strings.NewReader(`{"displayName":"x"}`))
	req.Header.Set("Origin", "http://elsewhere.example")
	r, err := c.hc.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	r.Body.Close()
	if r.StatusCode != 403 {
		t.Fatalf("%d", r.StatusCode)
	}
}

func TestRestartAfterRenameKeepsOneBuiltin(t *testing.T) {
	dir := t.TempDir()
	at := func(mut func(*config.Config)) (*App, *client) {
		a, ts := newApp(t, func(c *config.Config) {
			c.DataDir = dir
			if mut != nil {
				mut(c)
			}
		})
		return a, newClient(t, ts.URL)
	}
	_, c := at(func(c *config.Config) { c.AdminUser = "pat" })
	c.login("pat", "adminadmin")
	if code, b := c.account(map[string]any{"username": "paul", "newPassword": "new-password-1", "currentPassword": "adminadmin"}); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	// KLARKHUB_ADMIN_USER names an account only when it is created
	a, c2 := at(func(c *config.Config) { c.AdminUser = "someone" })
	if got := builtins(t, a); len(got) != 1 || got[0] != "paul" {
		t.Fatalf("builtins %v", got)
	}
	c2.login("paul", "new-password-1")

	// a password from the environment wins on every start, on the built-in account whatever its name
	force := func(c *config.Config) {
		c.AdminPassword, c.AdminPasswordVar = "env-password-1", "KLARKHUB_ADMIN_PASSWORD"
	}
	a, c3 := at(force)
	if got := builtins(t, a); len(got) != 1 || got[0] != "paul" {
		t.Fatalf("builtins %v", got)
	}
	c3.login("paul", "env-password-1")
	code, b := c3.account(map[string]any{"newPassword": "another-password", "currentPassword": "env-password-1"})
	if code != 409 || !strings.Contains(b, "KLARKHUB_ADMIN_PASSWORD") {
		t.Fatalf("locked password: %d %s", code, b)
	}
	if _, b := c3.do("GET", "/api/account", nil); !strings.Contains(string(b), `"passwordVar":"KLARKHUB_ADMIN_PASSWORD"`) {
		t.Fatalf("%s", b)
	}
	before, _ := a.Store.User("paul")
	a2, _ := at(force)
	after, _ := a2.Store.User("paul")
	if before.SessionVer != after.SessionVer || before.Hash != after.Hash {
		t.Fatal("an unchanged password must not end sessions on restart")
	}
}

func TestHubUsersTakingTheBuiltinNameNeverMakesASecondAccount(t *testing.T) {
	dir := t.TempDir()
	mut := func(c *config.Config) {
		c.DataDir = dir
		c.Users = []config.User{{Name: "admin", Hash: auth.Sha256Hash("env-user-pw"), Admin: true}}
	}
	for i := 0; i < 2; i++ {
		a, ts := newApp(t, mut)
		if got := builtins(t, a); len(got) != 1 {
			t.Fatalf("builtins %v", got)
		}
		c := newClient(t, ts.URL)
		c.login("admin", "env-user-pw")
		if _, b := c.do("GET", "/api/account", nil); !strings.Contains(string(b), `"editable":false`) || !strings.Contains(string(b), "HUB_USERS") {
			t.Fatalf("%s", b)
		}
		if code, _ := c.account(map[string]any{"displayName": "x"}); code != 409 {
			t.Fatalf("env account saved: %d", code)
		}
	}
}

func TestAccountsThatLeaveHubUsersAreDeletedOnStart(t *testing.T) {
	dir := t.TempDir()
	at := func(users ...config.User) (*App, *client) {
		a, ts := newApp(t, func(c *config.Config) { c.DataDir, c.Users = dir, users })
		return a, newClient(t, ts.URL)
	}
	bob := config.User{Name: "Bob", Hash: auth.Sha256Hash("bob-password"), Admin: true}
	eve := config.User{Name: "eve", Hash: auth.Sha256Hash("eve-password")}
	a, _ := at(bob, eve)
	hash, _ := auth.HashPassword("local-password")
	if err := a.Store.UpsertUser(store.User{Name: "lou", Hash: hash, Source: "local"}); err != nil {
		t.Fatal(err)
	}
	a, c := at(config.User{Name: "bob", Hash: bob.Hash, Admin: true}) // eve left, bob changed case
	if _, err := a.Store.User("eve"); !errors.Is(err, store.ErrNotFound) {
		t.Fatalf("eve is still there: %v", err)
	}
	if r, _ := c.do("POST", "/api/auth/login", map[string]any{"username": "eve", "password": "eve-password"}); r.StatusCode != 401 {
		t.Fatalf("eve signed in: %d", r.StatusCode)
	}
	c.login("bob", "bob-password")
	c.login("lou", "local-password")
	c.login("admin", "adminadmin")
}

func TestReadOnlyAccounts(t *testing.T) {
	_, ts := newApp(t, func(c *config.Config) {
		c.Directory.Mode = "mockldap"
		c.Users = []config.User{{Name: "envy", Hash: auth.Sha256Hash("envy-password")}}
		c.MockADFS = true
		c.MockUsers = []config.MockUser{{Name: "olga", Password: "olga-password"}}
	})
	for user, pw := range map[string]string{"envy": "envy-password", "user1": "user1pass"} {
		c := newClient(t, ts.URL)
		c.login(user, pw)
		if _, b := c.do("GET", "/api/account", nil); !strings.Contains(string(b), `"editable":false`) || !strings.Contains(string(b), "managedBy") {
			t.Fatalf("%s: %s", user, b)
		}
		if code, b := c.account(map[string]any{"newPassword": "new-password-1", "currentPassword": pw}); code != 409 {
			t.Fatalf("%s: %d %s", user, code, b)
		}
	}
	a := &App{}
	for _, src := range []string{"ldap", "oidc"} {
		if v := a.account(auth.User{Name: "x", Source: src}); v.Editable || v.ManagedBy == "" {
			t.Fatalf("%s: %+v", src, v)
		}
	}
}

func TestOldDatabaseAndOldCookie(t *testing.T) {
	dir := t.TempDir()
	a, _ := newApp(t, func(c *config.Config) { c.DataDir = dir })
	// what a hub before migration 006 left: no column, no record of the migration
	hash, _ := auth.HashPassword("old-password-1")
	if err := a.Store.SetPassword("admin", hash); err != nil {
		t.Fatal(err)
	}
	_ = a.Close()
	db, err := sql.Open("sqlite", filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	for _, q := range []string{
		`ALTER TABLE users DROP COLUMN session_ver`,
		`DELETE FROM schema_migrations WHERE name = '006_session_version.sql'`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatal(err)
		}
	}
	_ = db.Close()

	b, ts := newApp(t, func(c *config.Config) { c.DataDir = dir })
	u, err := b.Store.User("admin")
	if err != nil || u.SessionVer != 0 || u.Source != "builtin" {
		t.Fatalf("%+v %v", u, err)
	}
	old, _ := auth.NewSigner(mustKey(t, dir)).Sign(map[string]any{"u": "admin", "s": "db", "e": time.Now().Add(time.Hour).Unix()})
	req, _ := http.NewRequest("GET", ts.URL+"/api/auth/me", nil)
	req.AddCookie(&http.Cookie{Name: auth.CookieName, Value: old})
	r, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Body.Close()
	var me map[string]any
	_ = json.NewDecoder(r.Body).Decode(&me)
	if r.StatusCode != 200 || me["username"] != "admin" {
		t.Fatalf("old cookie: %d %v", r.StatusCode, me)
	}
}

func mustKey(t *testing.T, dir string) []byte {
	k, err := auth.LoadKey("test-key", dir)
	if err != nil {
		t.Fatal(err)
	}
	return k
}

func TestLoginOnceAfterRename(t *testing.T) {
	a, ts := newApp(t, nil)
	c := newClient(t, ts.URL)
	c.login("admin", "adminadmin")
	if code, b := c.account(map[string]any{"username": "paul", "currentPassword": "adminadmin"}); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	body, _ := json.Marshal(map[string]any{"code": "once-code", "expires": time.Now().Add(time.Minute).Unix()})
	if err := os.WriteFile(filepath.Join(a.Cfg.DataDir, auth.LoginOnceFile), body, 0o600); err != nil {
		t.Fatal(err)
	}
	fresh := newClient(t, ts.URL)
	if r, b := fresh.do("GET", "/login/once?code=once-code", nil); r.StatusCode != 302 {
		t.Fatalf("%d %s", r.StatusCode, b)
	}
	if code, b := fresh.me(); code != 200 || !strings.Contains(b, `"username":"paul"`) {
		t.Fatalf("%d %s", code, b)
	}
}

func TestPasswordChangeClosesOtherStreams(t *testing.T) {
	_, ts := newApp(t, nil)
	here, other := newClient(t, ts.URL), newClient(t, ts.URL)
	here.login("admin", "adminadmin")
	other.login("admin", "adminadmin")
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	req, _ := http.NewRequestWithContext(ctx, "GET", ts.URL+"/api/machines/mac/events", nil)
	r, err := other.hc.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Body.Close()
	buf := make([]byte, 512)
	if _, err := r.Body.Read(buf); err != nil {
		t.Fatal(err)
	}
	if code, b := here.account(map[string]any{"newPassword": "new-password-1", "currentPassword": "adminadmin"}); code != 200 {
		t.Fatalf("%d %s", code, b)
	}
	for {
		if _, err := r.Body.Read(buf); err != nil {
			break
		}
	}
	if ctx.Err() != nil {
		t.Fatal("the other session's stream stayed open")
	}
}
