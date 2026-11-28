package client

import (
	"context"
	"net/http"
)

// MailingList is the API's MailingList, without the contact counts.
type MailingList struct {
	ID          string   `json:"id"`
	ProjectID   string   `json:"project_id"`
	Name        string   `json:"name"`
	Description *string  `json:"description"`
	Footer      *string  `json:"footer"`
	DoubleOptIn bool     `json:"double_opt_in"`
	FormIDs     []string `json:"form_ids"`
	Archive     bool     `json:"archive"`
	ArchiveURL  string   `json:"archive_url"`
	CreatedAt   string   `json:"created_at"`
	UpdatedAt   string   `json:"updated_at"`
}

// CreateMailingList is mailing.lists.create's input.
type CreateMailingList struct {
	ProjectID   string   `json:"project_id"`
	Name        string   `json:"name"`
	Description *string  `json:"description,omitempty"`
	Footer      *string  `json:"footer,omitempty"`
	DoubleOptIn bool     `json:"double_opt_in"`
	FormIDs     []string `json:"form_ids"`
	Archive     bool     `json:"archive"`
}

// UpdateMailingList is mailing.lists.update's input. Description and
// Footer set to null clear them.
type UpdateMailingList struct {
	Name        *string          `json:"name,omitempty"`
	Description Nullable[string] `json:"description"`
	Footer      Nullable[string] `json:"footer"`
	DoubleOptIn *bool            `json:"double_opt_in,omitempty"`
	FormIDs     *[]string        `json:"form_ids,omitempty"`
	Archive     *bool            `json:"archive,omitempty"`
}

// CreateMailingList adds a list.
func (c *Client) CreateMailingList(ctx context.Context, in CreateMailingList) (*MailingList, error) {
	var out MailingList
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("mailing", "lists"), nil, in, &out)
}

// GetMailingList reads a list by ID.
func (c *Client) GetMailingList(ctx context.Context, id string) (*MailingList, error) {
	var out MailingList
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("mailing", "lists", id), nil, nil, &out)
}

// UpdateMailingList changes a list.
func (c *Client) UpdateMailingList(ctx context.Context, id string, in UpdateMailingList) (*MailingList, error) {
	body, err := patchBody(in, map[string]bool{"description": in.Description.Set, "footer": in.Footer.Set})
	if err != nil {
		return nil, err
	}
	var out MailingList
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("mailing", "lists", id), nil, body, &out)
}

// DeleteMailingList deletes a list with its contacts, broadcasts and
// sequences.
func (c *Client) DeleteMailingList(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("mailing", "lists", id), nil, nil, nil)
}

// SequenceStep is the API's SequenceStep.
type SequenceStep struct {
	ID         string `json:"id"`
	Position   int64  `json:"position"`
	DelayHours int64  `json:"delay_hours"`
	Subject    string `json:"subject"`
	BodyMD     string `json:"body_md"`
}

// Sequence is the API's Sequence, without the enrollment counts.
type Sequence struct {
	ID             string         `json:"id"`
	ListID         string         `json:"list_id"`
	Name           string         `json:"name"`
	Trigger        string         `json:"trigger"`
	Enabled        bool           `json:"enabled"`
	Tracking       bool           `json:"tracking"`
	GoalID         *string        `json:"goal_id"`
	GoalWindowDays int64          `json:"goal_window_days"`
	Steps          []SequenceStep `json:"steps"`
	CreatedAt      string         `json:"created_at"`
	UpdatedAt      string         `json:"updated_at"`
}

// StepInput is one step to save. A step sent with its ID keeps it and its
// deliveries; one without an ID is new.
type StepInput struct {
	ID         *string `json:"id,omitempty"`
	DelayHours int64   `json:"delay_hours"`
	Subject    string  `json:"subject"`
	BodyMD     string  `json:"body_md"`
}

// CreateSequence is mailing.sequences.create's input.
type CreateSequence struct {
	ListID         string      `json:"list_id"`
	Name           string      `json:"name"`
	Trigger        string      `json:"trigger"`
	Enabled        *bool       `json:"enabled,omitempty"`
	Tracking       *bool       `json:"tracking,omitempty"`
	GoalID         *string     `json:"goal_id,omitempty"`
	GoalWindowDays *int64      `json:"goal_window_days,omitempty"`
	Steps          []StepInput `json:"steps,omitempty"`
}

// UpdateSequence is mailing.sequences.update's input. GoalID set to null
// removes the goal. Steps replaces the list: steps left out are deleted.
type UpdateSequence struct {
	Name           *string          `json:"name,omitempty"`
	Trigger        *string          `json:"trigger,omitempty"`
	Enabled        *bool            `json:"enabled,omitempty"`
	Tracking       *bool            `json:"tracking,omitempty"`
	GoalID         Nullable[string] `json:"goal_id"`
	GoalWindowDays *int64           `json:"goal_window_days,omitempty"`
	Steps          *[]StepInput     `json:"steps,omitempty"`
}

// CreateSequence adds a sequence to a list.
func (c *Client) CreateSequence(ctx context.Context, in CreateSequence) (*Sequence, error) {
	var out Sequence
	return &out, c.do(ctx, http.MethodPost, c.workspacePath("mailing", "sequences"), nil, in, &out)
}

// GetSequence reads a sequence by ID.
func (c *Client) GetSequence(ctx context.Context, id string) (*Sequence, error) {
	var out Sequence
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("mailing", "sequences", id), nil, nil, &out)
}

// UpdateSequence changes a sequence.
func (c *Client) UpdateSequence(ctx context.Context, id string, in UpdateSequence) (*Sequence, error) {
	body, err := patchBody(in, map[string]bool{"goal_id": in.GoalID.Set})
	if err != nil {
		return nil, err
	}
	var out Sequence
	return &out, c.do(ctx, http.MethodPatch, c.workspacePath("mailing", "sequences", id), nil, body, &out)
}

// DeleteSequence deletes a sequence with its enrollments.
func (c *Client) DeleteSequence(ctx context.Context, id string) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("mailing", "sequences", id), nil, nil, nil)
}
