-- Open and click tracking for sequence step mail, opt-in per sequence.
--
-- A tracked delivery carries a random token that its pixel and link
-- redirects name, the original link URLs of its HTML body (the redirect
-- goes only to one of them), and the first open and click. No IP address,
-- user agent or hit count is kept. Erase deletes the delivery rows, so it
-- takes all of this with them.

ALTER TABLE mailing_sequences ADD COLUMN tracking INTEGER NOT NULL DEFAULT 0;

ALTER TABLE mailing_deliveries ADD COLUMN track_token TEXT;
ALTER TABLE mailing_deliveries ADD COLUMN track_links TEXT;   -- JSON array of URLs
ALTER TABLE mailing_deliveries ADD COLUMN opened_at INTEGER;
ALTER TABLE mailing_deliveries ADD COLUMN clicked_at INTEGER;
CREATE UNIQUE INDEX mailing_deliveries_track_token ON mailing_deliveries (track_token);

-- Addresses that turned tracking off on the manage page. Workspace-wide,
-- like suppressions: no sequence of the workspace tracks them.
CREATE TABLE mailing_tracking_optouts (
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  email TEXT NOT NULL,                   -- lower case
  created_at INTEGER NOT NULL,
  PRIMARY KEY (workspace_id, email)
) STRICT;
