-- Sequence conversion: a sequence may name an analytics goal of its
-- project, and a run converts when its contact's analytics person reaches
-- that goal within goal_window_days after the run started. The person is
-- matched by the email trait analytics announces with the goal.
--
-- A conversion row credits the run and the last step mail sent to it
-- before the goal (step_id, null when nothing was sent yet or the step was
-- deleted). It keeps no event, props or person ID. Erase deletes the
-- contact, which deletes its runs and their conversions with them.

ALTER TABLE mailing_sequences ADD COLUMN goal_id TEXT;
ALTER TABLE mailing_sequences ADD COLUMN goal_window_days INTEGER NOT NULL DEFAULT 30;

-- One row per run and goal: a run converts once, and naming another goal
-- starts its count over.
CREATE TABLE mailing_conversions (
  enrollment_id TEXT NOT NULL REFERENCES mailing_enrollments(id) ON DELETE CASCADE,
  goal_id TEXT NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  step_id TEXT REFERENCES mailing_steps(id) ON DELETE SET NULL,
  converted_at INTEGER NOT NULL,
  PRIMARY KEY (enrollment_id, goal_id)
) STRICT, WITHOUT ROWID;
CREATE INDEX mailing_conversions_goal ON mailing_conversions (workspace_id, goal_id, converted_at);
CREATE INDEX mailing_sequences_goal ON mailing_sequences (workspace_id, goal_id);
