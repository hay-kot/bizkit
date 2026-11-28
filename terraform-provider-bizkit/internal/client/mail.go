package client

import (
	"context"
	"net/http"
)

// SmtpSettings is the API's SmtpSettings: the saved SMTP account without
// its password.
type SmtpSettings struct {
	Host        string  `json:"host"`
	Port        int64   `json:"port"`
	Security    string  `json:"security"`
	Username    *string `json:"username"`
	HasPassword bool    `json:"has_password"`
}

// MailgunSettings is the API's MailgunSettings, without the API key.
type MailgunSettings struct {
	Domain    string `json:"domain"`
	Region    string `json:"region"`
	HasAPIKey bool   `json:"has_api_key"`
}

// MailSettings is the API's MailSettings: a workspace's own sender.
type MailSettings struct {
	Provider             string           `json:"provider"`
	FromName             string           `json:"from_name"`
	FromAddress          string           `json:"from_address"`
	ReplyTo              *string          `json:"reply_to"`
	SMTP                 *SmtpSettings    `json:"smtp"`
	Mailgun              *MailgunSettings `json:"mailgun"`
	HasWebhookSigningKey bool             `json:"has_webhook_signing_key"`
	WebhookURL           *string          `json:"webhook_url"`
	SecretsReadable      bool             `json:"secrets_readable"`
	VerifiedAt           *string          `json:"verified_at"`
	UpdatedAt            string           `json:"updated_at"`
}

// WorkspaceMail is mail.settings.get's answer. Settings is nil while the
// workspace sends through the instance.
type WorkspaceMail struct {
	Settings     *MailSettings `json:"settings"`
	InstanceFrom string        `json:"instance_from"`
	CanSave      bool          `json:"can_save"`
}

// SmtpInput is an SMTP account to save. A nil Password keeps the saved
// one only while host, port and username stay the same.
type SmtpInput struct {
	Host     string  `json:"host"`
	Port     int64   `json:"port"`
	Security string  `json:"security"`
	Username *string `json:"username,omitempty"`
	Password *string `json:"password,omitempty"`
}

// MailgunInput is a Mailgun account to save. A nil APIKey keeps the saved
// one only while the domain and region stay the same.
type MailgunInput struct {
	Domain string  `json:"domain"`
	Region *string `json:"region,omitempty"`
	APIKey *string `json:"api_key,omitempty"`
}

// PutMailSettings is mail.settings.put's input. Every put clears
// verified_at.
type PutMailSettings struct {
	Provider          string        `json:"provider"`
	FromName          string        `json:"from_name"`
	FromAddress       string        `json:"from_address"`
	ReplyTo           *string       `json:"reply_to,omitempty"`
	SMTP              *SmtpInput    `json:"smtp,omitempty"`
	Mailgun           *MailgunInput `json:"mailgun,omitempty"`
	WebhookSigningKey *string       `json:"webhook_signing_key,omitempty"`
}

// GetMailSettings reads the workspace's mail settings.
func (c *Client) GetMailSettings(ctx context.Context) (*WorkspaceMail, error) {
	var out WorkspaceMail
	return &out, c.do(ctx, http.MethodGet, c.workspacePath("mail", "settings"), nil, nil, &out)
}

// PutMailSettings saves the workspace's mail settings. It is a 409 when
// secrets come with an instance that has no secrets key.
func (c *Client) PutMailSettings(ctx context.Context, in PutMailSettings) (*MailSettings, error) {
	var out MailSettings
	return &out, c.do(ctx, http.MethodPut, c.workspacePath("mail", "settings"), nil, in, &out)
}

// DeleteMailSettings goes back to the instance's sender.
func (c *Client) DeleteMailSettings(ctx context.Context) error {
	return c.do(ctx, http.MethodDelete, c.workspacePath("mail", "settings"), nil, nil, nil)
}
