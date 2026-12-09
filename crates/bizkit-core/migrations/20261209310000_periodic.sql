-- One row per periodic handler. `next_at` is when it runs next. A process
-- locks the row until `locked_until` while it runs the handler, so two
-- processes never run one handler at once. Times are unix milliseconds.

CREATE TABLE periodic_runs (
    name TEXT NOT NULL PRIMARY KEY,
    next_at INTEGER NOT NULL,
    locked_until INTEGER
) STRICT;
