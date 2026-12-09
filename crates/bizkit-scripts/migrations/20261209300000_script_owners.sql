-- A script belongs to one item: a form or a feed. The owner and the hook
-- point are fixed after create, and an item has one script per hook point.
-- The shared script library and its `script_targets` table are gone.

-- The defaults only let the columns join a table that has rows. SQLite
-- can't add a NOT NULL column without one, and a rebuild of `scripts` would
-- drop `script_runs` through its cascade. Rows with no owner are deleted
-- below, and the API always sets both.
ALTER TABLE scripts ADD COLUMN target_kind TEXT NOT NULL DEFAULT '';
ALTER TABLE scripts ADD COLUMN target_id TEXT NOT NULL DEFAULT '';

-- A script with exactly one concrete target moves to it as its owner. The
-- owner kind follows from the hook point.
UPDATE scripts
SET target_kind = CASE
        WHEN hook IN ('forms.pre_validate', 'forms.submission_created') THEN 'forms.form'
        WHEN hook IN ('feeds.verify', 'feeds.event_received') THEN 'feeds.feed'
        ELSE ''
    END,
    target_id = COALESCE((
        SELECT MIN(t.target_id) FROM script_targets t
        WHERE t.script_id = scripts.id AND t.target_id <> '*'
    ), '')
WHERE (SELECT COUNT(*) FROM script_targets t WHERE t.script_id = scripts.id) = 1;

-- Scripts for every entity, for several entities or for an unknown hook
-- point have no single owner. Nothing is deployed yet, so they go with their
-- runs.
DELETE FROM script_runs
WHERE script_id IN (SELECT id FROM scripts WHERE target_kind = '' OR target_id = '');
DELETE FROM scripts WHERE target_kind = '' OR target_id = '';

-- Several async scripts could share an entity and hook point. The oldest
-- stays.
DELETE FROM script_runs
WHERE script_id IN (
    SELECT s.id FROM scripts s
    WHERE EXISTS (
        SELECT 1 FROM scripts o
        WHERE o.target_kind = s.target_kind AND o.target_id = s.target_id
          AND o.hook = s.hook AND o.id < s.id
    )
);
DELETE FROM scripts
WHERE EXISTS (
    SELECT 1 FROM scripts o
    WHERE o.target_kind = scripts.target_kind AND o.target_id = scripts.target_id
      AND o.hook = scripts.hook AND o.id < scripts.id
);

DROP TABLE script_targets;

CREATE UNIQUE INDEX scripts_owner_hook ON scripts (target_kind, target_id, hook);
