package provider

import (
	"context"
	"regexp"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework-validators/resourcevalidator"
	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure        = (*mailSettingsResource)(nil)
	_ resource.ResourceWithImportState      = (*mailSettingsResource)(nil)
	_ resource.ResourceWithConfigValidators = (*mailSettingsResource)(nil)
)

type mailSettingsResource struct{ client *client.Client }

func newMailSettingsResource() resource.Resource { return &mailSettingsResource{} }

type mailSettingsModel struct {
	ID                types.String  `tfsdk:"id"`
	FromName          types.String  `tfsdk:"from_name"`
	FromAddress       types.String  `tfsdk:"from_address"`
	ReplyTo           types.String  `tfsdk:"reply_to"`
	SMTP              *smtpModel    `tfsdk:"smtp"`
	Mailgun           *mailgunModel `tfsdk:"mailgun"`
	WebhookSigningKey types.String  `tfsdk:"webhook_signing_key"`
	WebhookURL        types.String  `tfsdk:"webhook_url"`
	VerifiedAt        types.String  `tfsdk:"verified_at"`
	UpdatedAt         types.String  `tfsdk:"updated_at"`
}

type smtpModel struct {
	Host     types.String `tfsdk:"host"`
	Port     types.Int64  `tfsdk:"port"`
	Security types.String `tfsdk:"security"`
	Username types.String `tfsdk:"username"`
	Password types.String `tfsdk:"password"`
}

type mailgunModel struct {
	Domain types.String `tfsdk:"domain"`
	Region types.String `tfsdk:"region"`
	APIKey types.String `tfsdk:"api_key"`
}

// fill reads what the server stores. Secrets never come back, so they
// keep the written value while the server says it has one, and go null
// when it has none or can't open them, so the next apply puts them again.
func (m *mailSettingsModel) fill(workspaceID string, s *client.MailSettings) {
	m.ID = types.StringValue(workspaceID)
	m.FromName = types.StringValue(s.FromName)
	m.FromAddress = types.StringValue(s.FromAddress)
	m.ReplyTo = types.StringPointerValue(s.ReplyTo)
	m.WebhookURL = types.StringPointerValue(s.WebhookURL)
	m.VerifiedAt = types.StringPointerValue(s.VerifiedAt)
	m.UpdatedAt = types.StringValue(s.UpdatedAt)
	m.WebhookSigningKey = keptSecret(m.WebhookSigningKey, s.HasWebhookSigningKey && s.SecretsReadable)
	if s.SMTP == nil {
		m.SMTP = nil
	} else {
		password := types.StringNull()
		if m.SMTP != nil {
			password = keptSecret(m.SMTP.Password, s.SMTP.HasPassword && s.SecretsReadable)
		}
		m.SMTP = &smtpModel{
			Host:     types.StringValue(s.SMTP.Host),
			Port:     types.Int64Value(s.SMTP.Port),
			Security: types.StringValue(s.SMTP.Security),
			Username: types.StringPointerValue(s.SMTP.Username),
			Password: password,
		}
	}
	if s.Mailgun == nil {
		m.Mailgun = nil
	} else {
		apiKey := types.StringNull()
		if m.Mailgun != nil {
			apiKey = keptSecret(m.Mailgun.APIKey, s.Mailgun.HasAPIKey && s.SecretsReadable)
		}
		m.Mailgun = &mailgunModel{
			Domain: types.StringValue(s.Mailgun.Domain),
			Region: types.StringValue(s.Mailgun.Region),
			APIKey: apiKey,
		}
	}
}

func keptSecret(written types.String, stored bool) types.String {
	if !stored {
		return types.StringNull()
	}
	return written
}

// put builds the PUT. It sends every secret the config has, because a
// left-out password survives only while the server stays the same. A
// webhook key removed from the config is sent empty, which deletes it.
func (m *mailSettingsModel) put(state *mailSettingsModel) client.PutMailSettings {
	in := client.PutMailSettings{
		Provider:          "smtp",
		FromName:          m.FromName.ValueString(),
		FromAddress:       m.FromAddress.ValueString(),
		ReplyTo:           stringPtr(m.ReplyTo),
		WebhookSigningKey: stringPtr(m.WebhookSigningKey),
	}
	if in.WebhookSigningKey == nil && state != nil && !state.WebhookSigningKey.IsNull() {
		in.WebhookSigningKey = client.Ptr("")
	}
	if m.SMTP != nil {
		in.SMTP = &client.SmtpInput{
			Host:     m.SMTP.Host.ValueString(),
			Port:     m.SMTP.Port.ValueInt64(),
			Security: m.SMTP.Security.ValueString(),
			Username: stringPtr(m.SMTP.Username),
			Password: stringPtr(m.SMTP.Password),
		}
	}
	if m.Mailgun != nil {
		in.Provider = "mailgun"
		in.Mailgun = &client.MailgunInput{
			Domain: m.Mailgun.Domain.ValueString(),
			Region: stringPtr(m.Mailgun.Region),
			APIKey: stringPtr(m.Mailgun.APIKey),
		}
	}
	return in
}

var mailgunDomain = regexp.MustCompile(`^[a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)+$`)

func (r *mailSettingsResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_mail_settings"
}

func (r *mailSettingsResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	text := []validator.String{trimmed(), stringvalidator.RegexMatches(nonBlank, "must not be blank")}
	optionalText := []validator.String{trimmed(), stringvalidator.RegexMatches(nonBlank, "must not be blank; leave it unset instead")}
	resp.Schema = schema.Schema{
		MarkdownDescription: "The provider's workspace's own mail account and sender, through SMTP or Mailgun. Declare it once per workspace. " +
			"Needs an API key with `workspace:admin`, and an instance with a secrets key (`secrets_key_env`). " +
			"Passwords and keys are in the state, so keep the state safe; bizkit never returns them. " +
			"Every change clears `verified_at`: send a test from the workspace's Email settings afterwards. " +
			"Destroying the resource sends the workspace's mail through the instance again.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The workspace ID.", PlanModifiers: keep},
			"from_name": schema.StringAttribute{
				Required: true, MarkdownDescription: "The sender's display name, 1 to 120 characters.",
				Validators: append([]validator.String{stringvalidator.LengthAtMost(120)}, text...),
			},
			"from_address": schema.StringAttribute{Required: true, Validators: text, MarkdownDescription: "The sender's address. The account must be allowed to send from it."},
			"reply_to":     schema.StringAttribute{Optional: true, Validators: optionalText, MarkdownDescription: "Where replies go, when not to the sender."},
			"smtp": schema.SingleNestedAttribute{
				Optional: true, MarkdownDescription: "The SMTP server that sends. Set exactly one of `smtp` and `mailgun`.",
				Attributes: map[string]schema.Attribute{
					"host": schema.StringAttribute{Required: true, Validators: text, MarkdownDescription: "The server's host name. It must be a public address."},
					"port": schema.Int64Attribute{
						Required: true, Validators: []validator.Int64{int64validator.Between(1, 65535)},
						MarkdownDescription: "The port, such as 465 for `tls` or 587 for `starttls`.",
					},
					"security": schema.StringAttribute{
						Required: true, Validators: []validator.String{stringvalidator.OneOf("tls", "starttls", "none")},
						MarkdownDescription: "`tls`, `starttls`, or `none` (development builds and loopback hosts only).",
					},
					"username": schema.StringAttribute{Optional: true, Validators: optionalText, MarkdownDescription: "The user name to sign in with."},
					"password": schema.StringAttribute{
						Optional: true, Sensitive: true,
						Validators:          []validator.String{stringvalidator.AlsoRequires(path.MatchRelative().AtParent().AtName("username"))},
						MarkdownDescription: "The password, required with `username`.",
					},
				},
			},
			"mailgun": schema.SingleNestedAttribute{
				Optional: true, MarkdownDescription: "The Mailgun account that sends. Set exactly one of `smtp` and `mailgun`.",
				Attributes: map[string]schema.Attribute{
					"domain": schema.StringAttribute{
						Required: true, MarkdownDescription: "The sending domain, such as `mg.example.com`, in lower case.",
						Validators: []validator.String{stringvalidator.RegexMatches(mailgunDomain, "must be a lower-case domain such as mg.example.com")},
					},
					"region": schema.StringAttribute{
						Optional: true, Computed: true, Default: stringdefault.StaticString("us"),
						Validators:          []validator.String{stringvalidator.OneOf("us", "eu")},
						MarkdownDescription: "`us` or `eu`, which picks the API host. Defaults to `us`.",
					},
					"api_key": schema.StringAttribute{Required: true, Sensitive: true, MarkdownDescription: "The Mailgun API key."},
				},
			},
			"webhook_signing_key": schema.StringAttribute{
				Optional: true, Sensitive: true,
				MarkdownDescription: "The Mailgun webhook signing key, to accept bounce and complaint events at `webhook_url`. Works with SMTP and Mailgun.",
			},
			"webhook_url": schema.StringAttribute{Computed: true, MarkdownDescription: "Where Mailgun posts this workspace's events.", PlanModifiers: keep},
			"verified_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When a test send last worked (RFC 3339); null after every change."},
			"updated_at":  schema.StringAttribute{Computed: true, MarkdownDescription: "When the settings last changed (RFC 3339)."},
		},
	}
}

func (r *mailSettingsResource) ConfigValidators(context.Context) []resource.ConfigValidator {
	return []resource.ConfigValidator{resourcevalidator.ExactlyOneOf(path.MatchRoot("smtp"), path.MatchRoot("mailgun"))}
}

func (r *mailSettingsResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *mailSettingsResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan mailSettingsModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.PutMailSettings(ctx, plan.put(nil))
	if err != nil {
		apiError(&resp.Diagnostics, "save the mail settings", err)
		return
	}
	plan.fill(r.client.WorkspaceID(), s)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *mailSettingsResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state mailSettingsModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	got, err := r.client.GetMailSettings(ctx)
	if err != nil {
		apiError(&resp.Diagnostics, "read the mail settings", err)
		return
	}
	if got.Settings == nil {
		resp.State.RemoveResource(ctx)
		return
	}
	state.fill(r.client.WorkspaceID(), got.Settings)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *mailSettingsResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state mailSettingsModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.PutMailSettings(ctx, plan.put(&state))
	if err != nil {
		apiError(&resp.Diagnostics, "save the mail settings", err)
		return
	}
	plan.fill(r.client.WorkspaceID(), s)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *mailSettingsResource) Delete(ctx context.Context, _ resource.DeleteRequest, resp *resource.DeleteResponse) {
	if err := r.client.DeleteMailSettings(ctx); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the mail settings", err)
	}
}

func (r *mailSettingsResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	importWorkspace(ctx, r.client, req, resp)
}
