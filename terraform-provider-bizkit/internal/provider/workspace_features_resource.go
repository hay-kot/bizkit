package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*workspaceFeaturesResource)(nil)
	_ resource.ResourceWithImportState = (*workspaceFeaturesResource)(nil)
)

type workspaceFeaturesResource struct{ client *client.Client }

func newWorkspaceFeaturesResource() resource.Resource { return &workspaceFeaturesResource{} }

type workspaceFeaturesModel struct {
	ID       types.String `tfsdk:"id"`
	Disabled types.Set    `tfsdk:"disabled"`
}

func (m *workspaceFeaturesModel) fill(ctx context.Context, workspaceID string, features []client.Feature, diags *diag.Diagnostics) {
	m.ID = types.StringValue(workspaceID)
	disabled := []string{}
	for _, f := range features {
		if !f.Enabled {
			disabled = append(disabled, f.Name)
		}
	}
	m.Disabled = setOf(ctx, disabled, diags)
}

func (r *workspaceFeaturesResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_workspace_features"
}

func (r *workspaceFeaturesResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	resp.Schema = schema.Schema{
		MarkdownDescription: "Which features (modules) are off in the provider's workspace. Declare it once per workspace. " +
			"Needs an API key with `workspace:admin`. A feature that is off keeps its data, and its API, MCP tools and pages refuse requests. " +
			"Destroying the resource turns every feature on again.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true, MarkdownDescription: "The workspace ID.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.UseStateForUnknown()},
			},
			"disabled": schema.SetAttribute{
				ElementType: types.StringType, Required: true,
				MarkdownDescription: "The features to turn off, such as `[\"mailing\"]`. Empty turns every feature on. " +
					"Names are the module names: `forms`, `webhooks`, `mailing`, `analytics`, `extensions` and any other compiled-in module.",
			},
		},
	}
}

func (r *workspaceFeaturesResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *workspaceFeaturesResource) put(ctx context.Context, plan *workspaceFeaturesModel, diags *diag.Diagnostics) {
	features, err := r.client.PutFeatures(ctx, client.PutFeatures{Disabled: stringSet(ctx, plan.Disabled, diags)})
	if err != nil {
		apiError(diags, "set the workspace features", err)
		return
	}
	plan.fill(ctx, r.client.WorkspaceID(), features, diags)
}

func (r *workspaceFeaturesResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan workspaceFeaturesModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	r.put(ctx, &plan, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *workspaceFeaturesResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state workspaceFeaturesModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	features, err := r.client.GetFeatures(ctx)
	if err != nil {
		apiError(&resp.Diagnostics, "read the workspace features", err)
		return
	}
	state.fill(ctx, r.client.WorkspaceID(), features, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *workspaceFeaturesResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan workspaceFeaturesModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	r.put(ctx, &plan, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *workspaceFeaturesResource) Delete(ctx context.Context, _ resource.DeleteRequest, resp *resource.DeleteResponse) {
	if _, err := r.client.PutFeatures(ctx, client.PutFeatures{Disabled: []string{}}); err != nil {
		apiError(&resp.Diagnostics, "turn every feature on", err)
	}
}

func (r *workspaceFeaturesResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	importWorkspace(ctx, r.client, req, resp)
}

// importWorkspace imports a per-workspace singleton, whose ID must be the
// provider's workspace.
func importWorkspace(ctx context.Context, c *client.Client, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	if c != nil && req.ID != c.WorkspaceID() {
		resp.Diagnostics.AddError("Wrong workspace",
			"Import this resource with the provider's workspace ID, "+c.WorkspaceID()+"; got "+req.ID+".")
		return
	}
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("id"), req.ID)...)
}
