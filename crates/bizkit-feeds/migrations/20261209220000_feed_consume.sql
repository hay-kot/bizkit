-- Consume: how long a feed keeps events, and where each reader stopped.

-- Both null keeps events forever. Count retention prunes in the insert
-- transaction; age retention prunes on ingest and on reads.
ALTER TABLE feeds ADD COLUMN retention_days INTEGER CHECK (retention_days BETWEEN 1 AND 365);
ALTER TABLE feeds ADD COLUMN retention_count INTEGER CHECK (retention_count BETWEEN 1 AND 1000000);

-- Age pruning deletes the oldest events by receive time.
CREATE INDEX feed_events_received ON feed_events (feed_id, received_at);

-- An optional server-held cursor per reader. `holder` is `token:<id>` or
-- `user:<id>`. Reading never moves it.
CREATE TABLE feed_cursors (
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    feed_id TEXT NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
    holder TEXT NOT NULL,
    seq INTEGER NOT NULL CHECK (seq >= 0),
    updated_at INTEGER NOT NULL,
    PRIMARY KEY (feed_id, holder)
) STRICT;
