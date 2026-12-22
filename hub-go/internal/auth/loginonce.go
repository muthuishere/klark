package auth

import (
	"crypto/subtle"
	"encoding/json"
	"net/http"
	"os"
	"path/filepath"
	"sync"
	"time"
)

// LoginOnceFile is the file in the data folder that holds a one-time local sign-in:
// {"code":"<random>","expires":<unix seconds>}. klark writes it (0600) just before it opens the
// browser; whoever can write the data folder can already sign in as admin, so this adds no power.
const LoginOnceFile = "login-once"

var loginOnceMu sync.Mutex

type loginOnce struct {
	Code    string `json:"code"`
	Expires int64  `json:"expires"`
}

// loginOnceH signs the browser in as the built-in admin when ?code= matches the login-once file and
// the file has not expired, then deletes the file (single use) and redirects to the hub's root.
func (s *Service) loginOnceH(w http.ResponseWriter, r *http.Request) {
	w.Header().Set("Cache-Control", "no-store")
	w.Header().Set("Referrer-Policy", "no-referrer")
	if !s.consumeLoginOnce(r.URL.Query().Get("code"), time.Now()) {
		http.Error(w, "this sign-in link is not valid any more: run klark hub open", http.StatusForbidden)
		return
	}
	u, err := s.Store.User(AdminName)
	if err != nil {
		http.Error(w, "no admin account", http.StatusForbidden)
		return
	}
	if err := s.startSession(w, r, Session{User: u.Name, Source: "db"}); err != nil {
		http.Error(w, "could not start a session", http.StatusInternalServerError)
		return
	}
	http.Redirect(w, r, s.cookiePath(), http.StatusFound)
}

// consumeLoginOnce reports whether code is the live one-time code, and removes the file when it is
// (or when it has expired). A wrong code leaves the file alone.
func (s *Service) consumeLoginOnce(code string, now time.Time) bool {
	if code == "" || s.Cfg.DataDir == "" {
		return false
	}
	loginOnceMu.Lock()
	defer loginOnceMu.Unlock()
	path := filepath.Join(s.Cfg.DataDir, LoginOnceFile)
	b, err := os.ReadFile(path)
	if err != nil {
		return false
	}
	var f loginOnce
	if json.Unmarshal(b, &f) != nil || f.Code == "" {
		return false
	}
	if now.Unix() > f.Expires {
		_ = os.Remove(path)
		return false
	}
	if subtle.ConstantTimeCompare([]byte(code), []byte(f.Code)) != 1 {
		return false
	}
	return os.Remove(path) == nil
}
