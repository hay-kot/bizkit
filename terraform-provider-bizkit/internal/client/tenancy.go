package client

import (
	"context"
	"net/http"
)

// Workspace is the API's Workspace.
type Workspace struct {
	ID        string `json:"id"`
	Slug      string `json:"slug"`
	Name      string `json:"name"`
	CreatedAt string `json:"created_at"`
}

// GetWorkspace reads a workspace by ID.
func (c *Client) GetWorkspace(ctx context.Context, workspaceID string) (*Workspace, error) {
	var out Workspace
	return &out, c.do(ctx, http.MethodGet, path(workspaceID), nil, &out)
}

// Project is the API's Project.
type Project struct {
	ID        string `json:"id"`
	Slug      string `json:"slug"`
	Name      string `json:"name"`
	CreatedAt string `json:"created_at"`
}

// CreateProject is projects.create's input. A nil Slug lets the server
// derive one from the name.
type CreateProject struct {
	Name string  `json:"name"`
	Slug *string `json:"slug,omitempty"`
}

// UpdateProject is projects.update's input. Nil fields stay as they are.
type UpdateProject struct {
	Name *string `json:"name,omitempty"`
	Slug *string `json:"slug,omitempty"`
}

type projectList struct {
	Items []Project `json:"items"`
}

// CreateProject adds a project.
func (c *Client) CreateProject(ctx context.Context, workspaceID string, in CreateProject) (*Project, error) {
	var out Project
	return &out, c.do(ctx, http.MethodPost, path(workspaceID, "projects"), in, &out)
}

// GetProject reads a project by ID.
func (c *Client) GetProject(ctx context.Context, workspaceID, id string) (*Project, error) {
	var out Project
	return &out, c.do(ctx, http.MethodGet, projectPath(workspaceID, id), nil, &out)
}

// ListProjects lists the workspace's projects.
func (c *Client) ListProjects(ctx context.Context, workspaceID string) ([]Project, error) {
	var out projectList
	err := c.do(ctx, http.MethodGet, path(workspaceID, "projects"), nil, &out)
	return out.Items, err
}

// UpdateProject changes a project's name or slug.
func (c *Client) UpdateProject(ctx context.Context, workspaceID, id string, in UpdateProject) (*Project, error) {
	var out Project
	return &out, c.do(ctx, http.MethodPatch, projectPath(workspaceID, id), in, &out)
}

// DeleteProject deletes a project and everything in it.
func (c *Client) DeleteProject(ctx context.Context, workspaceID, id string) error {
	return c.do(ctx, http.MethodDelete, projectPath(workspaceID, id), nil, nil)
}
