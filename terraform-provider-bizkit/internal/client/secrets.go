package client

import (
	"context"
	"net/http"
)

// SecretInfo is what the API shows of a secret: never the value.
type SecretInfo struct {
	Name      string `json:"name"`
	CreatedAt string `json:"created_at"`
	UpdatedAt string `json:"updated_at"`
}

// PutSecret is secrets.put's input.
type PutSecret struct {
	Value string `json:"value"`
}

type secretList struct {
	Items []SecretInfo `json:"items"`
}

// PutSecret creates a secret or replaces its value.
func (c *Client) PutSecret(ctx context.Context, workspaceID, projectID, name, value string) (*SecretInfo, error) {
	var out SecretInfo
	return &out, c.do(ctx, http.MethodPut, projectPath(workspaceID, projectID, "secrets", name), PutSecret{Value: value}, &out)
}

// GetSecret finds a secret in the project's list, because the API has no
// read for one secret. It returns a 404 APIError when the name is absent.
func (c *Client) GetSecret(ctx context.Context, workspaceID, projectID, name string) (*SecretInfo, error) {
	var out secretList
	if err := c.do(ctx, http.MethodGet, projectPath(workspaceID, projectID, "secrets"), nil, &out); err != nil {
		return nil, err
	}
	for i := range out.Items {
		if out.Items[i].Name == name {
			return &out.Items[i], nil
		}
	}
	return nil, &APIError{Status: http.StatusNotFound, Code: "not_found", Message: "no secret named " + name}
}

// DeleteSecret deletes a secret.
func (c *Client) DeleteSecret(ctx context.Context, workspaceID, projectID, name string) error {
	return c.do(ctx, http.MethodDelete, projectPath(workspaceID, projectID, "secrets", name), nil, nil)
}
