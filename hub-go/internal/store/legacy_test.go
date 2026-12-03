package store

import (
	"database/sql"
	"path/filepath"
	"testing"

	_ "modernc.org/sqlite"
)

// seedLegacy writes the tables a pre-0.12 hub.db holds: assets with "by", the C# machines table
// next to hub_machines, and messages with from_addr / to_addr. schema_migrations marks 001-005 as
// applied the way a hub that already ran those migrations would have it.
func seedLegacy(t *testing.T, path string) {
	t.Helper()
	db, err := sql.Open("sqlite", path)
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	for _, q := range []string{
		`CREATE TABLE assets (id INTEGER PRIMARY KEY AUTOINCREMENT, sha256 TEXT NOT NULL, size INTEGER NOT NULL, mime TEXT NOT NULL,
  name TEXT NOT NULL, ts INTEGER NOT NULL, machine TEXT NOT NULL, pane_id TEXT NOT NULL, direction TEXT NOT NULL, "by" TEXT NOT NULL)`,
		`CREATE TABLE machines (id TEXT PRIMARY KEY, host TEXT NOT NULL DEFAULT '', version TEXT NOT NULL DEFAULT '',
  first_seen INTEGER NOT NULL, last_seen INTEGER NOT NULL, connected INTEGER NOT NULL DEFAULT 0)`,
		`INSERT INTO machines VALUES ('m1', 'host', '0.1', 1, 2, 0)`,
		`CREATE TABLE hub_machines (name TEXT PRIMARY KEY COLLATE NOCASE, token_sha256 TEXT NOT NULL, created INTEGER NOT NULL,
  approved_by TEXT NOT NULL DEFAULT '')`,
		`INSERT INTO hub_machines VALUES ('Laptop', 'tok', 42, 'admin')`,
		`CREATE TABLE messages (id TEXT PRIMARY KEY, ts INTEGER NOT NULL, from_addr TEXT NOT NULL, to_addr TEXT NOT NULL,
  text TEXT NOT NULL, sender TEXT NOT NULL, ok INTEGER NOT NULL, error TEXT)`,
		`INSERT INTO messages VALUES ('x', 5, 'a', 'b', 'hi', 's', 1, NULL)`,
	} {
		if _, err := db.Exec(q); err != nil {
			t.Fatalf("%s: %v", q, err)
		}
	}
}

func TestUpgradeLegacyHubDB(t *testing.T) {
	path := filepath.Join(t.TempDir(), "hub.db")
	seedLegacy(t, path)

	for i := 0; i < 2; i++ { // the second open proves the repair is idempotent
		s, err := OpenPath(path)
		if err != nil {
			t.Fatalf("open %d: %v", i, err)
		}
		if err := s.AddAsset(Asset{SHA256: "abc", Size: 1, Mime: "image/png", Name: "a.png", Time: 1, Machine: "m", Pane: "p", Direction: "to_agent", By: "user:x"}); err != nil {
			t.Fatalf("AddAsset: %v", err)
		}
		ms, err := s.Machines()
		if err != nil {
			t.Fatalf("ListMachines: %v", err)
		}
		if len(ms) != 1 || ms[0].Name != "Laptop" || ms[0].SHA256 != "tok" {
			t.Fatalf("machines = %+v", ms)
		}
		if _, err := s.RecentMessages(10); err != nil {
			t.Fatalf("ListMessages: %v", err)
		}
		_ = s.Close()
	}
}
