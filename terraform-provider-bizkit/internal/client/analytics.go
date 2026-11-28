package client

import (
	"context"
	"encoding/json"
	"net/http"
	"net/url"
)

// Site is the API's Site: a project's analytics settings and snippet.
type Site struct {
	ProjectID    string   `json:"project_id"`
	Key          string   `json:"key"`
	Snippet      string   `json:"snippet"`
	Hostnames    []string `json:"hostnames"`
	IdentityMode string   `json:"identity_mode"`
	HasEvents    bool     `json:"has_events"`
	CreatedAt    string   `json:"created_at"`
	UpdatedAt    string   `json:"updated_at"`
}

// CreateSite is analytics.site.create's input.
type CreateSite struct {
	ProjectID string `json:"project_id"`
}

// UpdateSite is analytics.site.update's input. Nil fields are left as
// they are.
type UpdateSite struct {
	ProjectID    string    `json:"project_id"`
	Hostnames    *[]string `json:"hostnames,omitempty"`
	IdentityMode *string   `json:"identity_mode,omitempty"`
}

// CreateSite turns analytics on for a project. It is a 409 when the
// project already has a site.
func (c *Client) CreateSite(ctx context.Context, in CreateSite) (*Site, error) {
	var out Site
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("analytics", "site"), nil, in, &out)
}

// GetSite reads a project's site.
func (c *Client) GetSite(ctx context.Context, projectID string) (*Site, error) {
	var out Site
	q := url.Values{"project_id": {projectID}}
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("analytics", "site"), q, nil, &out)
}

// UpdateSite changes a project's site settings.
func (c *Client) UpdateSite(ctx context.Context, in UpdateSite) (*Site, error) {
	var out Site
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("analytics", "site"), nil, in, &out)
}

// Goal is the API's Goal. The API can't change a goal.
type Goal struct {
	ID        string `json:"id"`
	ProjectID string `json:"project_id"`
	Name      string `json:"name"`
	Kind      string `json:"kind"`
	Match     string `json:"match"`
	CreatedAt string `json:"created_at"`
}

// CreateGoal is analytics.goals.create's input.
type CreateGoal struct {
	ProjectID string `json:"project_id"`
	Name      string `json:"name"`
	Kind      string `json:"kind"`
	Match     string `json:"match"`
}

type goalList struct {
	Items []Goal `json:"items"`
}

// CreateGoal adds a goal.
func (c *Client) CreateGoal(ctx context.Context, in CreateGoal) (*Goal, error) {
	var out Goal
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("analytics", "goals"), nil, in, &out)
}

// ListGoals lists a project's goals.
func (c *Client) ListGoals(ctx context.Context, projectID string) ([]Goal, error) {
	var out goalList
	q := url.Values{"project_id": {projectID}}
	return out.Items, c.do(ctx, http.MethodGet, c.workspacePath("analytics", "goals"), q, nil, &out)
}

// GetGoal finds a goal of a project through the list, as the API has no
// get. It is an *APIError with status 404 when the goal is gone.
func (c *Client) GetGoal(ctx context.Context, projectID, id string) (*Goal, error) {
	goals, err := c.ListGoals(ctx, projectID)
	if err != nil {
		return nil, err
	}
	for i := range goals {
		if goals[i].ID == id {
			return &goals[i], nil
		}
	}
	return nil, &APIError{Status: http.StatusNotFound, Code: "not_found", Message: "no goal " + id + " in project " + projectID}
}

// DeleteGoal deletes a goal.
func (c *Client) DeleteGoal(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("analytics", "goals", id), nil, nil, nil)
}

// Step is one funnel step.
type Step struct {
	Kind  string `json:"kind"`
	Match string `json:"match"`
}

// Funnel is the API's Funnel.
type Funnel struct {
	ID         string `json:"id"`
	ProjectID  string `json:"project_id"`
	Name       string `json:"name"`
	Steps      []Step `json:"steps"`
	WindowDays int64  `json:"window_days"`
	CreatedAt  string `json:"created_at"`
	UpdatedAt  string `json:"updated_at"`
}

// CreateFunnel is analytics.funnels.create's input.
type CreateFunnel struct {
	ProjectID  string `json:"project_id"`
	Name       string `json:"name"`
	Steps      []Step `json:"steps"`
	WindowDays *int64 `json:"window_days,omitempty"`
}

// UpdateFunnel is analytics.funnels.update's input.
type UpdateFunnel struct {
	Name       *string `json:"name,omitempty"`
	Steps      *[]Step `json:"steps,omitempty"`
	WindowDays *int64  `json:"window_days,omitempty"`
}

// CreateFunnel adds a funnel.
func (c *Client) CreateFunnel(ctx context.Context, in CreateFunnel) (*Funnel, error) {
	var out Funnel
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("analytics", "funnels"), nil, in, &out)
}

// GetFunnel reads a funnel by ID.
func (c *Client) GetFunnel(ctx context.Context, id string) (*Funnel, error) {
	var out Funnel
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("analytics", "funnels", id), nil, nil, &out)
}

// UpdateFunnel changes a funnel.
func (c *Client) UpdateFunnel(ctx context.Context, id string, in UpdateFunnel) (*Funnel, error) {
	var out Funnel
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("analytics", "funnels", id), nil, in, &out)
}

// DeleteFunnel deletes a funnel.
func (c *Client) DeleteFunnel(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("analytics", "funnels", id), nil, nil, nil)
}

// Insight is the API's Insight, without the dashboards it is on. Query
// is the InsightQuery as the server stores it.
type Insight struct {
	ID        string          `json:"id"`
	ProjectID string          `json:"project_id"`
	Name      string          `json:"name"`
	Query     json.RawMessage `json:"query"`
	Range     string          `json:"range"`
	Display   string          `json:"display"`
	CreatedAt string          `json:"created_at"`
	UpdatedAt string          `json:"updated_at"`
}

// CreateInsight is analytics.insights.create's input.
type CreateInsight struct {
	ProjectID string          `json:"project_id"`
	Name      string          `json:"name"`
	Query     json.RawMessage `json:"query"`
	Range     *string         `json:"range,omitempty"`
	Display   *string         `json:"display,omitempty"`
}

// UpdateInsight is analytics.insights.update's input.
type UpdateInsight struct {
	Name    *string         `json:"name,omitempty"`
	Query   json.RawMessage `json:"query,omitempty"`
	Range   *string         `json:"range,omitempty"`
	Display *string         `json:"display,omitempty"`
}

// CreateInsight saves an insight.
func (c *Client) CreateInsight(ctx context.Context, in CreateInsight) (*Insight, error) {
	var out Insight
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("analytics", "insights"), nil, in, &out)
}

// GetInsight reads an insight by ID.
func (c *Client) GetInsight(ctx context.Context, id string) (*Insight, error) {
	var out Insight
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("analytics", "insights", id), nil, nil, &out)
}

// UpdateInsight changes an insight.
func (c *Client) UpdateInsight(ctx context.Context, id string, in UpdateInsight) (*Insight, error) {
	var out Insight
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("analytics", "insights", id), nil, in, &out)
}

// DeleteInsight deletes an insight and takes it off every dashboard.
func (c *Client) DeleteInsight(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("analytics", "insights", id), nil, nil, nil)
}

// Tile is one insight on a dashboard and its width in grid columns.
type Tile struct {
	InsightID string `json:"insight_id"`
	Width     int64  `json:"width"`
}

// Dashboard is the API's Dashboard.
type Dashboard struct {
	ID        string `json:"id"`
	ProjectID string `json:"project_id"`
	Name      string `json:"name"`
	Tiles     []Tile `json:"tiles"`
	CreatedAt string `json:"created_at"`
	UpdatedAt string `json:"updated_at"`
}

// CreateDashboard is analytics.dashboards.create's input.
type CreateDashboard struct {
	ProjectID string `json:"project_id"`
	Name      string `json:"name"`
	Tiles     []Tile `json:"tiles"`
}

// UpdateDashboard is analytics.dashboards.update's input. Tiles replaces
// the whole list.
type UpdateDashboard struct {
	Name  *string `json:"name,omitempty"`
	Tiles *[]Tile `json:"tiles,omitempty"`
}

// CreateDashboard adds a dashboard.
func (c *Client) CreateDashboard(ctx context.Context, in CreateDashboard) (*Dashboard, error) {
	var out Dashboard
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("analytics", "dashboards"), nil, in, &out)
}

// GetDashboard reads a dashboard by ID.
func (c *Client) GetDashboard(ctx context.Context, id string) (*Dashboard, error) {
	var out Dashboard
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("analytics", "dashboards", id), nil, nil, &out)
}

// UpdateDashboard changes a dashboard.
func (c *Client) UpdateDashboard(ctx context.Context, id string, in UpdateDashboard) (*Dashboard, error) {
	var out Dashboard
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("analytics", "dashboards", id), nil, in, &out)
}

// DeleteDashboard deletes a dashboard. Its insights stay.
func (c *Client) DeleteDashboard(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("analytics", "dashboards", id), nil, nil, nil)
}
