package auth

import (
	"encoding/json"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

func onceService(t *testing.T) (*Service, string) {
	t.Helper()
	dir := t.TempDir()
	st, err := store.OpenPath(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { st.Close() })
	s := New(st, config.Config{DataDir: dir, AdminPassword: "pw-for-test"}, NewSigner([]byte("k")))
	if err := s.Seed(); err != nil {
		t.Fatal(err)
	}
	return s, dir
}

func writeOnce(t *testing.T, dir, code string, expires time.Time) {
	t.Helper()
	b, _ := json.Marshal(loginOnce{Code: code, Expires: expires.Unix()})
	if err := os.WriteFile(filepath.Join(dir, LoginOnceFile), b, 0o600); err != nil {
		t.Fatal(err)
	}
}

func get(s *Service, code string) *httptest.ResponseRecorder {
	mux := http.NewServeMux()
	s.Mount(mux)
	w := httptest.NewRecorder()
	mux.ServeHTTP(w, httptest.NewRequest("GET", "/login/once?code="+code, nil))
	return w
}

func TestLoginOnce(t *testing.T) {
	s, dir := onceService(t)

	// valid: signs in as admin, redirects to /, deletes the file
	writeOnce(t, dir, "good-code", time.Now().Add(time.Minute))
	w := get(s, "good-code")
	if w.Code != http.StatusFound || w.Header().Get("Location") != "/" {
		t.Fatalf("valid code: %d %q", w.Code, w.Header().Get("Location"))
	}
	var cookie *http.Cookie
	for _, c := range w.Result().Cookies() {
		if c.Name == CookieName {
			cookie = c
		}
	}
	if cookie == nil {
		t.Fatal("no session cookie")
	}
	r := httptest.NewRequest("GET", "/api/auth/me", nil)
	r.AddCookie(cookie)
	if u, ok := s.Current(r); !ok || u.Name != AdminName || !u.Admin {
		t.Fatalf("cookie is not an admin session: %+v %v", u, ok)
	}
	if _, err := os.Stat(filepath.Join(dir, LoginOnceFile)); !os.IsNotExist(err) {
		t.Fatal("the file must be deleted after use")
	}

	// reuse: the same code no longer works, and sets no cookie
	w = get(s, "good-code")
	if w.Code != http.StatusForbidden || len(w.Result().Cookies()) != 0 {
		t.Fatalf("reuse: %d", w.Code)
	}

	// wrong code: refused, and the file stays for the right one
	writeOnce(t, dir, "right", time.Now().Add(time.Minute))
	if w = get(s, "wrong"); w.Code != http.StatusForbidden || len(w.Result().Cookies()) != 0 {
		t.Fatalf("wrong code: %d", w.Code)
	}
	if w = get(s, ""); w.Code != http.StatusForbidden {
		t.Fatalf("empty code: %d", w.Code)
	}
	if _, err := os.Stat(filepath.Join(dir, LoginOnceFile)); err != nil {
		t.Fatal("a wrong guess must not burn the code")
	}
	if w = get(s, "right"); w.Code != http.StatusFound {
		t.Fatalf("right code after a wrong one: %d", w.Code)
	}

	// expired: refused, and the file is removed
	writeOnce(t, dir, "late", time.Now().Add(-time.Second))
	if w = get(s, "late"); w.Code != http.StatusForbidden || len(w.Result().Cookies()) != 0 {
		t.Fatalf("expired: %d", w.Code)
	}
	if _, err := os.Stat(filepath.Join(dir, LoginOnceFile)); !os.IsNotExist(err) {
		t.Fatal("an expired file must be removed")
	}

	// no file at all, or a broken one
	if w = get(s, "anything"); w.Code != http.StatusForbidden {
		t.Fatalf("no file: %d", w.Code)
	}
	_ = os.WriteFile(filepath.Join(dir, LoginOnceFile), []byte("not json"), 0o600)
	if w = get(s, "anything"); w.Code != http.StatusForbidden {
		t.Fatalf("broken file: %d", w.Code)
	}
}
