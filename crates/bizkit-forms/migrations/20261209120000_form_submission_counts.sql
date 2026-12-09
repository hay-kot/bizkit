-- Form lists show each form's inbox and spam counts and its latest
-- submission. One grouped query per project reads them from this index
-- alone. The second index serves the status tabs of the submissions list.

CREATE INDEX form_submissions_counts
    ON form_submissions (workspace_id, project_id, form_id, status, created_at);

CREATE INDEX form_submissions_by_status ON form_submissions (form_id, status, id DESC);
