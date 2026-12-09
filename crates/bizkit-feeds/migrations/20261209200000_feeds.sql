-- Feeds and the events they collect. IDs are hyphenated UUIDv7 text and
-- every time is unix milliseconds.

CREATE TABLE feeds (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    -- The unguessable key in the ingest URL.
    public_key TEXT NOT NULL UNIQUE,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    -- The verifier as JSON: a typed enum, see the domain code.
    verifier TEXT NOT NULL,
    -- Where the provider's own event ID is: a header or a JSON pointer.
    event_id_from TEXT,
    max_body_bytes INTEGER NOT NULL CHECK (max_body_bytes BETWEEN 1 AND 8388608),
    -- The seq the next event gets. It moves in the transaction that inserts
    -- the event, so seq has no gaps.
    next_seq INTEGER NOT NULL DEFAULT 1,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX feeds_project ON feeds (project_id);

CREATE TABLE feed_events (
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    feed_id TEXT NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
    seq INTEGER NOT NULL,
    id TEXT NOT NULL,
    received_at INTEGER NOT NULL,
    -- `http`, or a source ref such as `forms.form:<id>` once feeds mirror
    -- other modules.
    origin TEXT NOT NULL,
    method TEXT NOT NULL,
    query TEXT,
    -- A JSON array of [name, value] pairs, names in lowercase.
    headers TEXT NOT NULL,
    content_type TEXT,
    body BLOB NOT NULL,
    provider_event_id TEXT,
    verified_by TEXT NOT NULL,
    PRIMARY KEY (feed_id, seq)
) STRICT;

-- A delivery the provider sends twice stores once.
CREATE UNIQUE INDEX feed_events_provider_event
    ON feed_events (feed_id, provider_event_id) WHERE provider_event_id IS NOT NULL;
