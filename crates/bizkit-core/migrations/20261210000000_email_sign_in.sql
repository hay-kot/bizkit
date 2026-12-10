-- no-transaction
-- Email sign-in: users may have no Google account, and pending email keys get a table.
-- Foreign keys stay off while users is rebuilt. The DROP would otherwise cascade
-- to sessions, memberships, invites and api_tokens. The script can run twice
-- (sqlx records it after it ends): the rebuild starts from whatever users holds.
PRAGMA foreign_keys = OFF;
BEGIN;
CREATE TABLE users_new (
    id TEXT NOT NULL PRIMARY KEY,
    google_sub TEXT UNIQUE,
    email TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    picture_url TEXT,
    hd TEXT,
    created_at INTEGER NOT NULL,
    last_sign_in_at INTEGER NOT NULL
) STRICT;
INSERT INTO users_new SELECT id, google_sub, lower(trim(email)), name, picture_url, NULLIF(hd, ''), created_at, last_sign_in_at FROM users;
DROP TABLE users;
ALTER TABLE users_new RENAME TO users;
CREATE TABLE IF NOT EXISTS email_sign_ins (
    token_hash TEXT NOT NULL PRIMARY KEY,
    code_hash TEXT NOT NULL,
    browser_hash TEXT NOT NULL,
    email TEXT NOT NULL,
    next TEXT NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0,
    created_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS email_sign_ins_email ON email_sign_ins (email, created_at DESC);
COMMIT;
PRAGMA foreign_keys = ON;
