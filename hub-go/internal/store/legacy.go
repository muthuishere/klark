package store

import (
	"fmt"
)

// repairLegacy upgrades a hub.db written by a pre-0.12 hub in place. The embedded migrations use
// CREATE TABLE IF NOT EXISTS, which is a no-op when an older table of the same name already exists,
// so the columns the current code needs are added or renamed here. Every step checks the live schema
// first, so it is safe to run on every start (and does nothing on a fresh database).
func (s *Store) repairLegacy() error {
	// assets: an earlier build named the uploader column "by"; the code writes "by_user".
	if has, err := s.hasColumn("assets", "by"); err != nil {
		return err
	} else if has {
		if user, err := s.hasColumn("assets", "by_user"); err != nil {
			return err
		} else if !user {
			if _, err := s.db.Exec(`ALTER TABLE assets RENAME COLUMN "by" TO by_user`); err != nil {
				return fmt.Errorf("upgrade assets: %w", err)
			}
		}
	}

	// machines: the C# hub kept (id, host, version, first_seen, last_seen, connected) here and the
	// machine tokens in hub_machines. Keep the old table as machines_legacy and move the tokens over.
	if tableExists, err := s.hasTable("machines"); err != nil {
		return err
	} else if tableExists {
		if name, err := s.hasColumn("machines", "name"); err != nil {
			return err
		} else if !name {
			if err := s.upgradeMachines(); err != nil {
				return fmt.Errorf("upgrade machines: %w", err)
			}
		}
	}

	// messages: the C# hub called the address columns from_addr / to_addr.
	for _, c := range [][2]string{{"from_addr", "from_"}, {"to_addr", "to_"}} {
		old, err := s.hasColumn("messages", c[0])
		if err != nil {
			return err
		}
		cur, err := s.hasColumn("messages", c[1])
		if err != nil {
			return err
		}
		if old && !cur {
			if _, err := s.db.Exec(`ALTER TABLE messages RENAME COLUMN ` + c[0] + ` TO ` + c[1]); err != nil {
				return fmt.Errorf("upgrade messages: %w", err)
			}
		}
	}
	if _, err := s.db.Exec(`UPDATE messages SET error = '' WHERE error IS NULL`); err != nil {
		return fmt.Errorf("upgrade messages: %w", err)
	}
	return nil
}

func (s *Store) upgradeMachines() error {
	tx, err := s.db.Begin()
	if err != nil {
		return err
	}
	defer func() { _ = tx.Rollback() }()
	// a machines_legacy left by an earlier attempt would block the rename
	if _, err := tx.Exec(`DROP TABLE IF EXISTS machines_legacy`); err != nil {
		return err
	}
	if _, err := tx.Exec(`ALTER TABLE machines RENAME TO machines_legacy`); err != nil {
		return err
	}
	if _, err := tx.Exec(`CREATE TABLE machines (
  name         TEXT PRIMARY KEY COLLATE NOCASE,
  token_sha256 TEXT NOT NULL,
  fleet        INTEGER NOT NULL DEFAULT 0,
  created      INTEGER NOT NULL,
  created_by   TEXT NOT NULL DEFAULT '',
  last_seen    INTEGER NOT NULL DEFAULT 0,
  version      TEXT NOT NULL DEFAULT '',
  protocol     INTEGER NOT NULL DEFAULT 0
)`); err != nil {
		return err
	}
	var n int
	if err := tx.QueryRow(`SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'hub_machines'`).Scan(&n); err != nil {
		return err
	}
	if n > 0 {
		if _, err := tx.Exec(`INSERT OR IGNORE INTO machines (name, token_sha256, fleet, created, created_by)
SELECT name, token_sha256, 0, created, COALESCE(approved_by, '') FROM hub_machines`); err != nil {
			return err
		}
	}
	return tx.Commit()
}

func (s *Store) hasTable(table string) (bool, error) {
	var n int
	err := s.db.QueryRow(`SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?`, table).Scan(&n)
	return n > 0, err
}

// hasColumn reports whether table has the column (false when the table does not exist).
func (s *Store) hasColumn(table, column string) (bool, error) {
	rows, err := s.db.Query(`SELECT name FROM pragma_table_info(?)`, table)
	if err != nil {
		return false, err
	}
	defer rows.Close()
	for rows.Next() {
		var name string
		if err := rows.Scan(&name); err != nil {
			return false, err
		}
		if name == column {
			return true, nil
		}
	}
	return false, rows.Err()
}
