// klarkhub is the klark hub: a Go API with the React UI embedded, in one binary.
//
//	klarkhub                 run the hub (configured by HUB_* and KLARKHUB_ADMIN_* environment variables)
//	klarkhub seed            create the built-in account from KLARKHUB_ADMIN_USER / _PASSWORD, print its name, exit
//	klarkhub reset-password  set the built-in account's password (read from stdin) and end its sessions
//	klarkhub healthcheck     exit 0 when the local hub answers /healthz (for the container HEALTHCHECK)
//	klarkhub hash-password   print a bcrypt hash for HUB_USERS (reads the password from stdin)
//	klarkhub hash-token      print the sha256 of a machine token for HUB_MACHINES (reads stdin)
package main

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"
	"time"

	"github.com/muthuishere/klark/hub-go/internal/app"
	"github.com/muthuishere/klark/hub-go/internal/auth"
	"github.com/muthuishere/klark/hub-go/internal/config"
	"github.com/muthuishere/klark/hub-go/internal/store"
	"github.com/muthuishere/klark/hub-go/internal/tokens"
)

// commands are the ones `version --commands` lists for klark.
var commands = []string{"seed", "reset-password"}

func main() {
	if len(os.Args) > 1 {
		switch os.Args[1] {
		case "healthcheck":
			os.Exit(healthcheck())
		case "hash-password", "hash-token":
			line, _ := bufio.NewReader(os.Stdin).ReadString('\n')
			line = strings.TrimRight(line, "\r\n")
			if os.Args[1] == "hash-token" {
				fmt.Println(tokens.Sha256Hex(line))
				return
			}
			h, err := auth.HashPassword(line)
			if err != nil {
				log.Fatal(err)
			}
			fmt.Println(h)
			return
		case "seed":
			name, err := seed(os.Getenv)
			if err != nil {
				log.Fatal(err)
			}
			fmt.Println(name)
			return
		case "reset-password":
			name, err := resetPassword(os.Getenv, os.Stdin)
			if err != nil {
				log.Fatal(err)
			}
			fmt.Println(name)
			return
		case "version":
			// An older klarkhub ignores --commands and prints its version, so klark can ask
			// before running a command that an older one would take as "start serving".
			if len(os.Args) > 2 && os.Args[2] == "--commands" {
				fmt.Println(strings.Join(commands, "\n"))
				return
			}
			fmt.Println(app.Version)
			return
		}
	}
	cfg, err := config.FromEnv(os.Getenv)
	if err != nil {
		log.Fatal(err)
	}
	a, err := app.New(cfg, nil)
	if err != nil {
		log.Fatal(err)
	}
	defer a.Close()

	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	a.StartBackground(ctx)

	srv := &http.Server{Addr: cfg.Addr, Handler: a.Handler(), ReadHeaderTimeout: 10 * time.Second, IdleTimeout: 120 * time.Second}
	done := make(chan struct{})
	go func() {
		<-ctx.Done()
		log.Printf("shutting down")
		sc, cancel := context.WithTimeout(context.Background(), 10*time.Second)
		defer cancel()
		// Held streams (machine links, SSE) would keep Shutdown waiting: drop them at the deadline.
		if err := srv.Shutdown(sc); err != nil {
			_ = srv.Close()
		}
		close(done)
	}()
	log.Printf("klarkhub %s listening on %s (base path %q, data %s)", app.Version, cfg.Addr, cfg.BasePath, cfg.DataDir)
	if err := srv.ListenAndServe(); err != nil && err != http.ErrServerClosed {
		log.Fatal(err)
	}
	<-done
}

// seed creates the built-in account in the data folder from the environment and exits, so that
// whoever installs a hub need not give its long-running process a password.
func seed(getenv func(string) string) (string, error) {
	cfg, err := config.FromEnv(getenv)
	if err != nil {
		return "", err
	}
	if len(cfg.AdminPassword) < config.MinPassword || len(cfg.AdminPassword) > config.MaxPassword {
		return "", fmt.Errorf("seed: %s must hold %d to %d characters", config.EnvAdminPassword, config.MinPassword, config.MaxPassword)
	}
	st, err := store.Open(cfg.DataDir)
	if err != nil {
		return "", err
	}
	defer st.Close()
	s := auth.New(st, cfg, nil)
	if err := s.Seed(); err != nil {
		return "", err
	}
	u, err := s.Builtin()
	if err != nil {
		return "", err
	}
	return u.Name, nil
}

// resetPassword sets the built-in account's password from in and ends its sessions. It works
// while a hub is running on the same data folder, and never creates a database or an account.
func resetPassword(getenv func(string) string, in io.Reader) (string, error) {
	cfg, err := config.FromEnv(getenv)
	if err != nil {
		return "", err
	}
	line, _ := bufio.NewReader(in).ReadString('\n')
	pw := strings.TrimRight(line, "\r\n")
	if len(pw) < config.MinPassword || len(pw) > config.MaxPassword {
		return "", fmt.Errorf("reset-password: send %d to %d characters on stdin", config.MinPassword, config.MaxPassword)
	}
	if _, err := os.Stat(filepath.Join(cfg.DataDir, "hub.db")); err != nil {
		return "", fmt.Errorf("reset-password: no hub.db in %s (HUB_DATA_DIR)", cfg.DataDir)
	}
	st, err := store.Open(cfg.DataDir)
	if err != nil {
		return "", err
	}
	defer st.Close()
	u, err := st.BuiltinUser()
	if err != nil {
		return "", fmt.Errorf("reset-password: no built-in account: %w", err)
	}
	s := auth.New(st, cfg, nil)
	if lock := s.PasswordLock(u); lock != "" {
		return "", errors.New("reset-password: " + lock)
	}
	for _, e := range cfg.Users {
		if strings.EqualFold(e.Name, u.Name) {
			return "", errors.New("reset-password: HUB_USERS sets this password on every start: change it there")
		}
	}
	if u.Hash, err = auth.HashPassword(pw); err != nil {
		return "", err
	}
	if err := st.UpdateAccount(u.Name, u, true); err != nil {
		return "", err
	}
	return u.Name, nil
}

// healthcheck asks this machine's own hub for /healthz.
func healthcheck() int {
	addr := os.Getenv("HUB_ADDR")
	if addr == "" {
		addr = ":7470"
	}
	host, port, err := net.SplitHostPort(addr)
	if err != nil {
		return 1
	}
	if host == "" || host == "0.0.0.0" || host == "::" {
		host = "127.0.0.1"
	}
	c := http.Client{Timeout: 3 * time.Second}
	resp, err := c.Get("http://" + net.JoinHostPort(host, port) + "/healthz")
	if err != nil {
		return 1
	}
	defer resp.Body.Close()
	if resp.StatusCode != 200 {
		return 1
	}
	return 0
}
