-- Why a delivery was refused, for debugging a verifier. The newest 50 per
-- feed stay. The body is never stored.

CREATE TABLE feed_rejections (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    feed_id TEXT NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
    at INTEGER NOT NULL,
    reason TEXT NOT NULL,
    -- The filtered header set an event would store, as [name, value] pairs.
    headers TEXT NOT NULL
) STRICT;

CREATE INDEX feed_rejections_newest ON feed_rejections (feed_id, at DESC, id DESC);

-- When the ingest key last changed; null for a feed that never rotated.
ALTER TABLE feeds ADD COLUMN key_rotated_at INTEGER;
