package main

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/muthuishere/klark/hub-go/internal/store"
)

func TestSeed(t *testing.T) {
	dir := t.TempDir()
	env := func(m map[string]string) func(string) string {
		return func(k string) string {
			if k == "HUB_DATA_DIR" {
				return dir
			}
			return m[k]
		}
	}
	for _, bad := range []map[string]string{
		nil,
		{"KLARKHUB_ADMIN_PASSWORD": "short"},
		{"KLARKHUB_ADMIN_PASSWORD": "long-enough-pw", "KLARKHUB_ADMIN_USER": "not a name"},
		{"HUB_ADMIN_PASSWORD": "short"},
	} {
		if _, err := seed(env(bad)); err == nil {
			t.Fatalf("%v accepted", bad)
		} else if strings.Contains(err.Error(), "short") || strings.Contains(err.Error(), "long-enough-pw") {
			t.Fatalf("a value is in the message: %v", err)
		}
	}
	name, err := seed(env(map[string]string{"KLARKHUB_ADMIN_USER": "pat", "KLARKHUB_ADMIN_PASSWORD": "new-password-1", "HUB_ADMIN_PASSWORD": "old-password-1"}))
	if err != nil || name != "pat" {
		t.Fatalf("%q %v", name, err)
	}
	st, err := store.OpenPath(filepath.Join(dir, "hub.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer st.Close()
	if rows, _ := st.Users(); len(rows) != 1 || rows[0].Name != "pat" || rows[0].Source != "builtin" {
		t.Fatalf("%+v", rows)
	}
}
