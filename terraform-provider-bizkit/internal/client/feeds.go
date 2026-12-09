package client

import (
	"context"
	"encoding/json"
	"net/http"
)

// EventIDSource says where a sender puts its own ID for a delivery: one
// of Header and Pointer is set.
type EventIDSource struct {
	Header  *string `json:"header,omitempty"`
	Pointer *string `json:"pointer,omitempty"`
}

// PresetInput is the short form of a feed verifier: a provider preset and
// the names of the project secrets that hold its key.
type PresetInput struct {
	Preset  string   `json:"preset"`
	Secrets []string `json:"secrets"`
}

// Feed is the API's Feed. Verifier is the full config as the server
// expanded it, kept as raw JSON because its shape depends on its kind.
type Feed struct {
	ID             string          `json:"id"`
	Name           string          `json:"name"`
	Enabled        bool            `json:"enabled"`
	IngestURL      string          `json:"ingest_url"`
	Verifier       json.RawMessage `json:"verifier"`
	EventIDFrom    *EventIDSource  `json:"event_id_from"`
	MaxBodyBytes   int64           `json:"max_body_bytes"`
	RetentionDays  *int64          `json:"retention_days"`
	RetentionCount *int64          `json:"retention_count"`
	CreatedAt      string          `json:"created_at"`
	UpdatedAt      string          `json:"updated_at"`
}

// CreateFeed is feeds.create's input. Verifier is a PresetInput or a full
// verifier config, as JSON.
type CreateFeed struct {
	Name           string          `json:"name"`
	Verifier       json.RawMessage `json:"verifier"`
	Enabled        *bool           `json:"enabled,omitempty"`
	EventIDFrom    *EventIDSource  `json:"event_id_from,omitempty"`
	MaxBodyBytes   *int64          `json:"max_body_bytes,omitempty"`
	RetentionDays  *int64          `json:"retention_days,omitempty"`
	RetentionCount *int64          `json:"retention_count,omitempty"`
}

// UpdateFeed is feeds.update's input. Unset fields stay as they are. A
// null EventIDFrom, RetentionDays or RetentionCount clears it.
type UpdateFeed struct {
	Name           *string                 `json:"name,omitempty"`
	Enabled        *bool                   `json:"enabled,omitempty"`
	Verifier       json.RawMessage         `json:"verifier,omitempty"`
	EventIDFrom    Nullable[EventIDSource] `json:"event_id_from"`
	MaxBodyBytes   *int64                  `json:"max_body_bytes,omitempty"`
	RetentionDays  Nullable[int64]         `json:"retention_days"`
	RetentionCount Nullable[int64]         `json:"retention_count"`
}

// CreateFeed adds a feed to a project.
func (c *Client) CreateFeed(ctx context.Context, workspaceID, projectID string, in CreateFeed) (*Feed, error) {
	var out Feed
	return &out, c.do(ctx, http.MethodPost, projectPath(workspaceID, projectID, "feeds"), in, &out)
}

// GetFeed reads a feed by ID.
func (c *Client) GetFeed(ctx context.Context, workspaceID, projectID, id string) (*Feed, error) {
	var out Feed
	return &out, c.do(ctx, http.MethodGet, projectPath(workspaceID, projectID, "feeds", id), nil, &out)
}

// UpdateFeed changes a feed.
func (c *Client) UpdateFeed(ctx context.Context, workspaceID, projectID, id string, in UpdateFeed) (*Feed, error) {
	body, err := patchBody(in, map[string]bool{
		"event_id_from":   in.EventIDFrom.Set,
		"retention_days":  in.RetentionDays.Set,
		"retention_count": in.RetentionCount.Set,
	})
	if err != nil {
		return nil, err
	}
	var out Feed
	return &out, c.do(ctx, http.MethodPatch, projectPath(workspaceID, projectID, "feeds", id), body, &out)
}

// DeleteFeed deletes a feed, its events and its scripts.
func (c *Client) DeleteFeed(ctx context.Context, workspaceID, projectID, id string) error {
	return c.do(ctx, http.MethodDelete, projectPath(workspaceID, projectID, "feeds", id), nil, nil)
}
