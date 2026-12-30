-- A sign-in cookie carries the account's session_ver; changing it ends the account's sessions (ADR 0018).
-- Existing rows stay at 0, which cookies made before this column also mean.
ALTER TABLE users ADD COLUMN session_ver INTEGER NOT NULL DEFAULT 0;
