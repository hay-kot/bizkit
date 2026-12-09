package client

import (
	"context"
	"net/http"
)

// FieldDef is a field a form accepts.
type FieldDef struct {
	Name      string   `json:"name"`
	Kind      string   `json:"kind"`
	Label     *string  `json:"label,omitempty"`
	Required  bool     `json:"required"`
	MaxLength *int64   `json:"max_length,omitempty"`
	Options   []string `json:"options"`
	Multiple  bool     `json:"multiple"`
}

// Form is the API's Form, less the counts the provider doesn't keep.
type Form struct {
	ID           string     `json:"id"`
	Name         string     `json:"name"`
	Enabled      bool       `json:"enabled"`
	PublicKey    string     `json:"public_key"`
	Endpoint     string     `json:"endpoint"`
	ChallengeURL string     `json:"challenge_url"`
	Fields       []FieldDef `json:"fields"`
	BotCheck     string     `json:"bot_check"`
	MinFillMs    int64      `json:"min_fill_ms"`
	RedirectURL  *string    `json:"redirect_url"`
	CreatedAt    string     `json:"created_at"`
	UpdatedAt    string     `json:"updated_at"`
}

// CreateForm is forms.create's input. Nil fields take the server default.
type CreateForm struct {
	Name        string     `json:"name"`
	Enabled     *bool      `json:"enabled,omitempty"`
	Fields      []FieldDef `json:"fields,omitempty"`
	BotCheck    *string    `json:"bot_check,omitempty"`
	MinFillMs   *int64     `json:"min_fill_ms,omitempty"`
	RedirectURL *string    `json:"redirect_url,omitempty"`
}

// UpdateForm is forms.update's input. Nil fields stay as they are. An
// empty RedirectURL removes the redirect.
type UpdateForm struct {
	Name        *string     `json:"name,omitempty"`
	Enabled     *bool       `json:"enabled,omitempty"`
	Fields      *[]FieldDef `json:"fields,omitempty"`
	BotCheck    *string     `json:"bot_check,omitempty"`
	MinFillMs   *int64      `json:"min_fill_ms,omitempty"`
	RedirectURL *string     `json:"redirect_url,omitempty"`
}

// CreateForm adds a form to a project.
func (c *Client) CreateForm(ctx context.Context, workspaceID, projectID string, in CreateForm) (*Form, error) {
	var out Form
	return &out, c.do(ctx, http.MethodPost, projectPath(workspaceID, projectID, "forms"), in, &out)
}

// GetForm reads a form by ID.
func (c *Client) GetForm(ctx context.Context, workspaceID, projectID, id string) (*Form, error) {
	var out Form
	return &out, c.do(ctx, http.MethodGet, projectPath(workspaceID, projectID, "forms", id), nil, &out)
}

// UpdateForm changes a form.
func (c *Client) UpdateForm(ctx context.Context, workspaceID, projectID, id string, in UpdateForm) (*Form, error) {
	var out Form
	return &out, c.do(ctx, http.MethodPatch, projectPath(workspaceID, projectID, "forms", id), in, &out)
}

// DeleteForm deletes a form, its submissions and its scripts.
func (c *Client) DeleteForm(ctx context.Context, workspaceID, projectID, id string) error {
	return c.do(ctx, http.MethodDelete, projectPath(workspaceID, projectID, "forms", id), nil, nil)
}
