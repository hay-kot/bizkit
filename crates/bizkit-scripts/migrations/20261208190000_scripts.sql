-- Scripts, the entities they bind to, and their recorded runs. IDs are
-- hyphenated UUIDv7 text and every time is unix milliseconds.

CREATE TABLE scripts (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    -- The hook point ID. Fixed after create.
    hook TEXT NOT NULL,
    name TEXT NOT NULL,
    source TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1 CHECK (enabled IN (0, 1)),
    -- Saved test cases, a JSON array. Nothing reads it yet.
    tests TEXT NOT NULL DEFAULT '[]',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
) STRICT;

CREATE INDEX scripts_project_hook ON scripts (project_id, hook);

-- One row per entity a script binds to. `target_id` is `*` for every entity.
-- `hook` and `sync` repeat the script's, so the unique index below can see
-- them.
CREATE TABLE script_targets (
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    script_id TEXT NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
    hook TEXT NOT NULL,
    sync INTEGER NOT NULL CHECK (sync IN (0, 1)),
    target_id TEXT NOT NULL,
    PRIMARY KEY (script_id, target_id)
) STRICT;

-- At most one sync script per entity on a hook point, as a constraint.
CREATE UNIQUE INDEX script_targets_one_sync
    ON script_targets (project_id, hook, target_id) WHERE sync = 1;

CREATE TABLE script_runs (
    id TEXT NOT NULL PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES workspaces (id) ON DELETE CASCADE,
    project_id TEXT NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    script_id TEXT NOT NULL REFERENCES scripts (id) ON DELETE CASCADE,
    cause TEXT NOT NULL CHECK (cause IN ('sync', 'event', 'test')),
    status TEXT NOT NULL CHECK (status IN ('ok', 'error', 'timeout', 'invalid_output', 'busy')),
    -- The job attempt, for runs caused by an event.
    attempt INTEGER,
    duration_ms INTEGER NOT NULL,
    error TEXT,
    -- A JSON array of log lines.
    logs TEXT NOT NULL,
    -- The returned value as JSON.
    output TEXT,
    created_at INTEGER NOT NULL
) STRICT;

CREATE INDEX script_runs_newest ON script_runs (script_id, created_at DESC, id DESC);
