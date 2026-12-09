package client

import (
	"context"
	"net/http"
)

// Script is the API's Script.
type Script struct {
	ID         string `json:"id"`
	TargetKind string `json:"target_kind"`
	TargetID   string `json:"target_id"`
	Hook       string `json:"hook"`
	Name       string `json:"name"`
	Source     string `json:"source"`
	Enabled    bool   `json:"enabled"`
	CreatedAt  string `json:"created_at"`
	UpdatedAt  string `json:"updated_at"`
}

// CreateScript is scripts.create's input. A nil Name is the hook ID, a
// nil Enabled is on.
type CreateScript struct {
	TargetKind string  `json:"target_kind"`
	TargetID   string  `json:"target_id"`
	Hook       string  `json:"hook"`
	Name       *string `json:"name,omitempty"`
	Source     string  `json:"source"`
	Enabled    *bool   `json:"enabled,omitempty"`
}

// UpdateScript is scripts.update's input. The owner and hook never change.
type UpdateScript struct {
	Name    *string `json:"name,omitempty"`
	Source  *string `json:"source,omitempty"`
	Enabled *bool   `json:"enabled,omitempty"`
}

// CreateScript adds a script to a form or feed of the project.
func (c *Client) CreateScript(ctx context.Context, workspaceID, projectID string, in CreateScript) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodPost, projectPath(workspaceID, projectID, "scripts"), in, &out)
}

// GetScript reads a script by ID.
func (c *Client) GetScript(ctx context.Context, workspaceID, projectID, id string) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodGet, projectPath(workspaceID, projectID, "scripts", id), nil, &out)
}

// UpdateScript changes a script.
func (c *Client) UpdateScript(ctx context.Context, workspaceID, projectID, id string, in UpdateScript) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodPatch, projectPath(workspaceID, projectID, "scripts", id), in, &out)
}

// DeleteScript deletes a script and its run log.
func (c *Client) DeleteScript(ctx context.Context, workspaceID, projectID, id string) error {
	return c.do(ctx, http.MethodDelete, projectPath(workspaceID, projectID, "scripts", id), nil, nil)
}
