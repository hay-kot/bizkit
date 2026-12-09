-- The periodic `forms.challenge_cleanup` deletes expired challenges in every
-- workspace at once, so the expiry index no longer starts with the workspace.

DROP INDEX form_used_challenges_expiry;
CREATE INDEX form_used_challenges_expiry ON form_used_challenges (expires_at);
