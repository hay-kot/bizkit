-- Challenge forms need an HMAC key and a table of used challenges. Forms
-- created before the key existed get one here; new forms get theirs on
-- create, so the column is never NULL again.

UPDATE forms SET challenge_key = lower(hex(randomblob(32))) WHERE challenge_key IS NULL;

-- A solved ALTCHA challenge may be used once. Rows are useless after
-- `expires_at` and are pruned by the next insert in the same workspace.
CREATE TABLE form_used_challenges (
    challenge TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    form_id TEXT NOT NULL REFERENCES forms (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
) STRICT;

CREATE INDEX form_used_challenges_expiry ON form_used_challenges (workspace_id, expires_at);

-- The spam cap counts a form's recent spam rows.
CREATE INDEX form_submissions_recent ON form_submissions (form_id, status, created_at);
