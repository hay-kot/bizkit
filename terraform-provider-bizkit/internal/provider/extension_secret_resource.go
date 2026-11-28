package provider

import (
	"context"
	"regexp"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*extensionSecretResource)(nil)
	_ resource.ResourceWithImportState = (*extensionSecretResource)(nil)
)

type extensionSecretResource struct{ client *client.Client }

func newExtensionSecretResource() resource.Resource { return &extensionSecretResource{} }

type extensionSecretModel struct {
	ID        types.String `tfsdk:"id"`
	ProjectID types.String `tfsdk:"project_id"`
	Name      types.String `tfsdk:"name"`
	Value     types.String `tfsdk:"value"`
	UpdatedAt types.String `tfsdk:"updated_at"`
}

var secretName = regexp.MustCompile(`^[A-Z][A-Z0-9_]{0,63}$`)

func (m *extensionSecretModel) fill(s *client.Secret) {
	m.ID = types.StringValue(m.ProjectID.ValueString() + "/" + s.Name)
	m.Name = types.StringValue(s.Name)
	m.UpdatedAt = types.StringValue(s.UpdatedAt)
}

func (r *extensionSecretResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_extension_secret"
}

func (r *extensionSecretResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	replace := []planmodifier.String{stringplanmodifier.RequiresReplace()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A project secret that async scripts read as `ctx.secrets.<NAME>`. Needs an API key with `extensions:write`, " +
			"and an instance with a secrets key (`secrets_key_env`). The value is in the state, so keep the state safe. " +
			"bizkit never returns it: a value changed outside OpenTofu shows no diff, and one the instance key can't open is put again on the next apply.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true, MarkdownDescription: "`<project_id>/<name>`.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.UseStateForUnknown()},
			},
			"project_id": schema.StringAttribute{Required: true, MarkdownDescription: "The project it belongs to. Changing it replaces the secret.", PlanModifiers: replace},
			"name": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				Validators:          []validator.String{stringvalidator.RegexMatches(secretName, "must be an upper-case letter, then up to 63 upper-case letters, digits or _")},
				MarkdownDescription: "The name, such as `SLACK_TOKEN`: an upper-case letter, then up to 63 upper-case letters, digits or `_`. Changing it replaces the secret.",
			},
			"value": schema.StringAttribute{
				Required: true, Sensitive: true, MarkdownDescription: "The value, 1 byte to 4 KiB.",
				Validators: []validator.String{stringvalidator.LengthBetween(1, 4096)},
			},
			"updated_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When the value was last set (RFC 3339)."},
		},
	}
}

func (r *extensionSecretResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *extensionSecretResource) put(ctx context.Context, plan *extensionSecretModel) error {
	s, err := r.client.PutSecret(ctx, plan.ProjectID.ValueString(), plan.Name.ValueString(), plan.Value.ValueString())
	if err != nil {
		return err
	}
	plan.fill(s)
	return nil
}

func (r *extensionSecretResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan extensionSecretModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.put(ctx, &plan); err != nil {
		apiError(&resp.Diagnostics, "put the secret", err)
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *extensionSecretResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state extensionSecretModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetSecret(ctx, state.ProjectID.ValueString(), state.Name.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the secret", err)
		return
	}
	state.fill(s)
	if !s.Readable {
		state.Value = types.StringNull()
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *extensionSecretResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan extensionSecretModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.put(ctx, &plan); err != nil {
		apiError(&resp.Diagnostics, "put the secret", err)
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *extensionSecretResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state extensionSecretModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	err := r.client.DeleteSecret(ctx, state.ProjectID.ValueString(), state.Name.ValueString())
	if err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the secret", err)
	}
}

func (r *extensionSecretResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	projectID, name, ok := strings.Cut(req.ID, "/")
	if !ok || projectID == "" || name == "" {
		resp.Diagnostics.AddError("Invalid import ID", "Import a secret as <project_id>/<name>; got "+req.ID+".")
		return
	}
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("id"), req.ID)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("project_id"), projectID)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("name"), name)...)
}
