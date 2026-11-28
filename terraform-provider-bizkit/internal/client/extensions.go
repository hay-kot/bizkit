package client

import (
	"context"
	"encoding/json"
	"net/http"
)

// ScriptTarget is one entity a script runs for.
type ScriptTarget struct {
	ID    string  `json:"id"`
	Label *string `json:"label"`
}

// Script is the API's Script. Tests is the TestCase array as the server
// stores it.
type Script struct {
	ID        string          `json:"id"`
	ProjectID string          `json:"project_id"`
	Hook      string          `json:"hook"`
	Sync      bool            `json:"sync"`
	Targets   []ScriptTarget  `json:"targets"`
	Name      string          `json:"name"`
	Source    string          `json:"source"`
	Tests     json.RawMessage `json:"tests"`
	Enabled   bool            `json:"enabled"`
	Available bool            `json:"available"`
	CreatedAt string          `json:"created_at"`
	UpdatedAt string          `json:"updated_at"`
}

// CreateScript is extensions.scripts.create's input. A nil Tests gets one
// case on the point's sample input.
type CreateScript struct {
	ProjectID string          `json:"project_id"`
	Hook      string          `json:"hook"`
	Name      string          `json:"name"`
	Source    string          `json:"source"`
	Enabled   *bool           `json:"enabled,omitempty"`
	TargetIDs []string        `json:"target_ids,omitempty"`
	Tests     json.RawMessage `json:"tests,omitempty"`
}

// UpdateScript is extensions.scripts.update's input. TargetIDs and Tests
// replace the whole list.
type UpdateScript struct {
	Name      *string         `json:"name,omitempty"`
	Source    *string         `json:"source,omitempty"`
	Enabled   *bool           `json:"enabled,omitempty"`
	TargetIDs *[]string       `json:"target_ids,omitempty"`
	Tests     json.RawMessage `json:"tests,omitempty"`
}

// CreateScript adds a script. It is a 409 when a sync point already has a
// script for one of its targets.
func (c *Client) CreateScript(ctx context.Context, in CreateScript) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("extensions", "scripts"), nil, in, &out)
}

// GetScript reads a script by ID.
func (c *Client) GetScript(ctx context.Context, id string) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("extensions", "scripts", id), nil, nil, &out)
}

// UpdateScript changes a script.
func (c *Client) UpdateScript(ctx context.Context, id string, in UpdateScript) (*Script, error) {
	var out Script
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("extensions", "scripts", id), nil, in, &out)
}

// DeleteScript deletes a script and its runs.
func (c *Client) DeleteScript(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("extensions", "scripts", id), nil, nil, nil)
}

// Secret is the API's Secret. The value never comes back; Readable is
// false when the instance key can't open it.
type Secret struct {
	Name      string `json:"name"`
	UpdatedAt string `json:"updated_at"`
	Readable  bool   `json:"readable"`
}

// PutSecret is the body of extensions.secrets.put.
type PutSecret struct {
	Value string `json:"value"`
}

type secretList struct {
	Items   []Secret `json:"items"`
	CanSave bool     `json:"can_save"`
}

// PutSecret sets a project secret. It is a 409 when the instance has no
// secrets key.
func (c *Client) PutSecret(ctx context.Context, projectID, name, value string) (*Secret, error) {
	var out Secret
	path := c.workspacePath("extensions", "projects", projectID, "secrets", name)
	return &out, c.do(ctx, http.MethodPut, path, nil, PutSecret{Value: value}, &out)
}

// ListSecrets lists a project's secrets, without values.
func (c *Client) ListSecrets(ctx context.Context, projectID string) ([]Secret, error) {
	var out secretList
	path := c.workspacePath("extensions", "projects", projectID, "secrets")
	return out.Items, c.do(ctx, http.MethodGet, path, nil, nil, &out)
}

// GetSecret finds a secret through the list, as the API has no get. It is
// an *APIError with status 404 when the secret is gone.
func (c *Client) GetSecret(ctx context.Context, projectID, name string) (*Secret, error) {
	secrets, err := c.ListSecrets(ctx, projectID)
	if err != nil {
		return nil, err
	}
	for i := range secrets {
		if secrets[i].Name == name {
			return &secrets[i], nil
		}
	}
	return nil, &APIError{Status: http.StatusNotFound, Code: "not_found", Message: "no secret " + name + " in project " + projectID}
}

// DeleteSecret deletes a project secret.
func (c *Client) DeleteSecret(ctx context.Context, projectID, name string) error {
	path := c.workspacePath("extensions", "projects", projectID, "secrets", name)
	return c.do(ctx, http.MethodDelete, path, nil, nil, nil)
}
