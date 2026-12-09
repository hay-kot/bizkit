-- Forms and the submissions static pages post to them. IDs are hyphenated
-- UUIDv7 text and every time is unix milliseconds.

CREATE TABLE forms (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    -- The unguessable key in the public URL, `/f/<public_key>`.
    public_key TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    -- Field definitions, a JSON array. Nothing reads it yet: a form keeps
    -- every non-control field.
    fields TEXT NOT NULL DEFAULT '[]',
    bot_check TEXT NOT NULL DEFAULT 'honeypot' CHECK (bot_check IN ('honeypot', 'challenge')),
    min_fill_ms INTEGER NOT NULL DEFAULT 0,
    redirect_url TEXT,
    -- The HMAC key of the ALTCHA challenge. NULL until challenges exist.
    challenge_key TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX forms_project ON forms (project_id, name);

CREATE TABLE form_submissions (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    form_id TEXT NOT NULL REFERENCES forms (id) ON DELETE CASCADE,
    status TEXT NOT NULL CHECK (status IN ('inbox', 'spam')),
    spam_reason TEXT,
    -- The fields as a JSON object: a string, or an array for repeated names.
    data TEXT NOT NULL,
    user_agent TEXT,
    referer TEXT,
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX form_submissions_newest ON form_submissions (form_id, id DESC);
