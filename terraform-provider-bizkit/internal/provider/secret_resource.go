package provider

import (
	"context"
	"regexp"

	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*secretResource)(nil)
	_ resource.ResourceWithImportState = (*secretResource)(nil)
)

type secretResource struct{ client *client.Client }

func newSecretResource() resource.Resource { return &secretResource{} }

type secretModel struct {
	ID          types.String `tfsdk:"id"`
	WorkspaceID types.String `tfsdk:"workspace_id"`
	ProjectID   types.String `tfsdk:"project_id"`
	Name        types.String `tfsdk:"name"`
	Value       types.String `tfsdk:"value"`
	UpdatedAt   types.String `tfsdk:"updated_at"`
}

var secretName = regexp.MustCompile(`^[A-Z][A-Z0-9_]{0,63}$`)

func (m *secretModel) fill(s *client.SecretInfo) {
	m.ID = types.StringValue(m.ProjectID.ValueString() + "/" + s.Name)
	m.Name = types.StringValue(s.Name)
	m.UpdatedAt = types.StringValue(s.UpdatedAt)
}

func (r *secretResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_secret"
}

func (r *secretResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	replace := []planmodifier.String{stringplanmodifier.RequiresReplace()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A project secret. Scripts read it as `ctx.secrets.<NAME>`, and feed verifiers name it for their key. " +
			"The server needs a secrets key to store one. The value is in the state, so keep the state safe. " +
			"The API never returns a value: one changed outside OpenTofu shows no diff, and an imported secret has no value until the next apply puts it.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true, MarkdownDescription: "`<project_id>/<name>`.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.UseStateForUnknown()},
			},
			"workspace_id": workspaceIDAttribute(),
			"project_id":   schema.StringAttribute{Required: true, MarkdownDescription: "The project it belongs to. Changing it replaces the secret.", PlanModifiers: replace},
			"name": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				Validators:          []validator.String{stringvalidator.RegexMatches(secretName, "must be an upper-case letter, then up to 63 upper-case letters, digits or _")},
				MarkdownDescription: "The name, such as `STRIPE_KEY`: upper-case letters, digits and `_`, starting with a letter, at most 64. Changing it replaces the secret.",
			},
			"value": schema.StringAttribute{
				Required: true, Sensitive: true, MarkdownDescription: "The value, 1 byte to 4 KiB.",
				Validators: []validator.String{stringvalidator.LengthBetween(1, 4096)},
			},
			"updated_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When the value last changed (RFC 3339)."},
		},
	}
}

func (r *secretResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *secretResource) put(ctx context.Context, workspace string, plan *secretModel) error {
	s, err := r.client.PutSecret(ctx, workspace, plan.ProjectID.ValueString(), plan.Name.ValueString(), plan.Value.ValueString())
	if err != nil {
		return err
	}
	plan.WorkspaceID = types.StringValue(workspace)
	plan.fill(s)
	return nil
}

func (r *secretResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan secretModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	workspace := resolveWorkspace(r.client, plan.WorkspaceID, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.put(ctx, workspace, &plan); err != nil {
		apiError(&resp.Diagnostics, "put the secret", err)
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *secretResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state secretModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetSecret(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.Name.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the secret", err)
		return
	}
	state.fill(s)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *secretResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state secretModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.put(ctx, state.WorkspaceID.ValueString(), &plan); err != nil {
		apiError(&resp.Diagnostics, "put the secret", err)
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *secretResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state secretModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	err := r.client.DeleteSecret(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.Name.ValueString())
	if err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the secret", err)
	}
}

func (r *secretResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	workspace, parts, err := importID(req.ID, 2)
	if err != nil {
		resp.Diagnostics.AddError("Invalid import ID", "Import a secret as [<workspace_id>/]<project_id>/<name>; "+err.Error()+".")
		return
	}
	setImportAttrs(ctx, r.client, resp, workspace, map[string]string{
		"id": parts[0] + "/" + parts[1], "project_id": parts[0], "name": parts[1],
	})
}
