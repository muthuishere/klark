package main

import (
	"strings"
	"testing"

	"github.com/muthuishere/klark/hub-go/internal/auth"
	"github.com/muthuishere/klark/hub-go/internal/store"
)

func TestResetPassword(t *testing.T) {
	dir := t.TempDir()
	env := func(more map[string]string) func(string) string {
		return func(k string) string {
			if k == "HUB_DATA_DIR" {
				return dir
			}
			return more[k]
		}
	}
	if _, err := resetPassword(env(nil), strings.NewReader("new-password-1\n")); err == nil {
		t.Fatal("reset without a hub.db")
	}
	if _, err := seed(env(map[string]string{"KLARKHUB_ADMIN_USER": "pat", "KLARKHUB_ADMIN_PASSWORD": "first-password"})); err != nil {
		t.Fatal(err)
	}
	// a second handle stands for the running hub
	running, err := store.Open(dir)
	if err != nil {
		t.Fatal(err)
	}
	defer running.Close()
	before, _ := running.BuiltinUser()

	if _, err := resetPassword(env(nil), strings.NewReader("short\n")); err == nil || strings.Contains(err.Error(), "short") {
		t.Fatalf("%v", err)
	}
	if _, err := resetPassword(env(map[string]string{"KLARKHUB_ADMIN_PASSWORD": "env-password-1"}), strings.NewReader("new-password-1\n")); err == nil || !strings.Contains(err.Error(), "KLARKHUB_ADMIN_PASSWORD sets this password") {
		t.Fatalf("%v", err)
	}
	name, err := resetPassword(env(nil), strings.NewReader("new-password-1\r\n"))
	if err != nil || name != "pat" {
		t.Fatalf("%q %v", name, err)
	}
	after, _ := running.BuiltinUser()
	if !auth.VerifyPassword(after.Hash, "new-password-1") || after.SessionVer == before.SessionVer || after.Name != "pat" {
		t.Fatalf("%+v", after)
	}
	if rows, _ := running.Users(); len(rows) != 1 {
		t.Fatalf("%+v", rows)
	}
}
