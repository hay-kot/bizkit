-- Mirrors: which captured records a feed stores as events. A source is an
-- entity another module owns, named like a hook target (`forms.form`, a
-- form ID). There is no foreign key to the owner; core's target deletion
-- cleanup removes the rows in the transaction that deletes the entity.
CREATE TABLE feed_sources (
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    feed_id TEXT NOT NULL REFERENCES feeds (id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL,
    source_id TEXT NOT NULL,
    PRIMARY KEY (feed_id, source_kind, source_id)
) STRICT;

-- Finds the feeds that mirror one source: on every captured record, and for
-- the source's page in the UI.
CREATE INDEX feed_sources_source ON feed_sources (project_id, source_kind, source_id);
