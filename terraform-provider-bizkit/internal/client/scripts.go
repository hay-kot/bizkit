package client

import (
	"context"
	"encoding/json"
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

// Expect is a test case's expectation: Kind is "any" or "output", and
// Output holds the expected return value for "output".
type Expect struct {
	Kind   string          `json:"kind"`
	Output json.RawMessage `json:"output,omitempty"`
}

// FetchReply is the canned answer to ctx.fetch in a test case.
type FetchReply struct {
	Status int64  `json:"status"`
	Body   string `json:"body,omitempty"`
}

// TestCase is the API's TestCase.
type TestCase struct {
	Name        string            `json:"name"`
	Input       json.RawMessage   `json:"input"`
	Expect      Expect            `json:"expect"`
	LogsContain *string           `json:"logs_contain,omitempty"`
	FetchReply  *FetchReply       `json:"fetch_reply,omitempty"`
	Secrets     map[string]string `json:"secrets,omitempty"`
}

// TestCaseList is the API's TestCaseList.
type TestCaseList struct {
	Items []TestCase `json:"items"`
}

// PutTestCases is scripts.tests.put's input. It replaces the saved list.
type PutTestCases struct {
	Cases []TestCase `json:"cases"`
}

// ListTestCases reads the saved test cases of a script.
func (c *Client) ListTestCases(ctx context.Context, workspaceID, projectID, scriptID string) ([]TestCase, error) {
	var out TestCaseList
	err := c.do(ctx, http.MethodGet, projectPath(workspaceID, projectID, "scripts", scriptID, "tests"), nil, &out)
	return out.Items, err
}

// PutTestCases replaces the saved test cases of a script.
func (c *Client) PutTestCases(ctx context.Context, workspaceID, projectID, scriptID string, cases []TestCase) ([]TestCase, error) {
	if cases == nil {
		cases = []TestCase{}
	}
	var out TestCaseList
	err := c.do(ctx, http.MethodPut, projectPath(workspaceID, projectID, "scripts", scriptID, "tests"), PutTestCases{Cases: cases}, &out)
	return out.Items, err
}
