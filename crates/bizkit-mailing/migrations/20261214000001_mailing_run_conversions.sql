-- The conversions that count now: on the sequence's current goal and
-- within its current window. A shorter window hides conversions recorded
-- under a longer one; every report and run list reads this view.
CREATE VIEW mailing_run_conversions AS
SELECT v.enrollment_id, v.workspace_id, e.sequence_id, v.step_id, v.converted_at,
       e.created_at AS started_at
FROM mailing_conversions v
JOIN mailing_enrollments e ON e.id = v.enrollment_id AND e.workspace_id = v.workspace_id
JOIN mailing_sequences q ON q.id = e.sequence_id AND q.workspace_id = v.workspace_id
WHERE v.goal_id = q.goal_id
  AND v.converted_at < e.created_at + q.goal_window_days * 86400000;
