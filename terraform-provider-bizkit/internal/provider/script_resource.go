package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*scriptResource)(nil)
	_ resource.ResourceWithImportState = (*scriptResource)(nil)
)

type scriptResource struct{ client *client.Client }

func newScriptResource() resource.Resource { return &scriptResource{} }

type scriptModel struct {
	ID          types.String `tfsdk:"id"`
	WorkspaceID types.String `tfsdk:"workspace_id"`
	ProjectID   types.String `tfsdk:"project_id"`
	TargetKind  types.String `tfsdk:"target_kind"`
	TargetID    types.String `tfsdk:"target_id"`
	Hook        types.String `tfsdk:"hook"`
	Name        types.String `tfsdk:"name"`
	Source      types.String `tfsdk:"source"`
	Enabled     types.Bool   `tfsdk:"enabled"`
	CreatedAt   types.String `tfsdk:"created_at"`
	TestCases   types.List   `tfsdk:"test_cases"`
}

// fill copies what the API returned into the model. It leaves the
// workspace and project alone, which the API doesn't return.
func (m *scriptModel) fill(s *client.Script) {
	m.ID = types.StringValue(s.ID)
	m.TargetKind = types.StringValue(s.TargetKind)
	m.TargetID = types.StringValue(s.TargetID)
	m.Hook = types.StringValue(s.Hook)
	m.Name = types.StringValue(s.Name)
	m.Source = types.StringValue(s.Source)
	m.Enabled = types.BoolValue(s.Enabled)
	m.CreatedAt = types.StringValue(s.CreatedAt)
}

func (r *scriptResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_script"
}

func (r *scriptResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	replace := []planmodifier.String{stringplanmodifier.RequiresReplace()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A QuickJS script that belongs to one form or feed and runs at one hook point of it, such as `forms.submission_created`. " +
			"An item has at most one script per hook point. The script is deleted with its item. " +
			"The owner and the hook never change, so changing either replaces the script.",
		Attributes: map[string]schema.Attribute{
			"id":           schema.StringAttribute{Computed: true, MarkdownDescription: "The script ID.", PlanModifiers: keep},
			"workspace_id": workspaceIDAttribute(),
			"project_id":   schema.StringAttribute{Required: true, MarkdownDescription: "The project of the owning item. Changing it replaces the script.", PlanModifiers: replace},
			"target_kind": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				Validators:          []validator.String{stringvalidator.OneOf("forms.form", "feeds.feed")},
				MarkdownDescription: "The kind of the owning item: `forms.form` or `feeds.feed`. It must be the kind of the hook point. Changing it replaces the script.",
			},
			"target_id": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				MarkdownDescription: "The ID of the owning form or feed, which must be in the project. Changing it replaces the script.",
			},
			"hook": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				MarkdownDescription: "The hook point ID, such as `forms.submission_created` or `feeds.verify`. Changing it replaces the script.",
			},
			"name": schema.StringAttribute{
				Optional: true, Computed: true, PlanModifiers: keep, Validators: []validator.String{trimmed()},
				MarkdownDescription: "The display name, 1 to 120 characters. The hook point's ID when left out.",
			},
			"source": schema.StringAttribute{
				Required:            true,
				MarkdownDescription: "The JavaScript module, at most 64 KiB, whose default export runs. `file()` reads it from a file.",
			},
			"enabled": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(true),
				MarkdownDescription: "Whether the script runs. Defaults to `true`.",
			},
			"created_at":       schema.StringAttribute{Computed: true, MarkdownDescription: "When it was created (RFC 3339).", PlanModifiers: keep},
			testCasesAttribute: testCasesAttributeSchema(),
		},
	}
}

func (r *scriptResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *scriptResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan scriptModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	workspace := resolveWorkspace(r.client, plan.WorkspaceID, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.CreateScript(ctx, workspace, plan.ProjectID.ValueString(), client.CreateScript{
		TargetKind: plan.TargetKind.ValueString(),
		TargetID:   plan.TargetID.ValueString(),
		Hook:       plan.Hook.ValueString(),
		Name:       stringPtr(plan.Name),
		Source:     plan.Source.ValueString(),
		Enabled:    client.Ptr(plan.Enabled.ValueBool()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the script", err)
		return
	}
	plan.WorkspaceID = types.StringValue(workspace)
	plan.fill(s)
	r.saveTestCases(ctx, &plan, types.ListNull(testCaseType), &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

// saveTestCases puts the planned cases and puts what the server stored
// into plan. A null plan means the provider leaves the cases alone. On
// failure it sets plan's cases to stored, the list that is still on the
// server, and returns false.
func (r *scriptResource) saveTestCases(ctx context.Context, plan *scriptModel, stored types.List, diags *diag.Diagnostics) bool {
	if plan.TestCases.IsNull() || plan.TestCases.IsUnknown() {
		plan.TestCases = types.ListNull(testCaseType)
		return true
	}
	cases := testCasesRequest(ctx, plan.TestCases, diags)
	if diags.HasError() {
		plan.TestCases = stored
		return false
	}
	saved, err := r.client.PutTestCases(ctx, plan.WorkspaceID.ValueString(), plan.ProjectID.ValueString(), plan.ID.ValueString(), cases)
	if err != nil {
		testCasesError(diags, err)
		plan.TestCases = stored
		return false
	}
	plan.TestCases = testCasesFromAPI(ctx, plan.TestCases, saved, diags)
	return !diags.HasError()
}

func (r *scriptResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state scriptModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetScript(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the script", err)
		return
	}
	state.fill(s)
	if !state.TestCases.IsNull() {
		cases, err := r.client.ListTestCases(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
		if err != nil {
			apiError(&resp.Diagnostics, "read the test cases", err)
			return
		}
		state.TestCases = testCasesFromAPI(ctx, state.TestCases, cases, &resp.Diagnostics)
	}
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *scriptResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state scriptModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.UpdateScript(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString(), client.UpdateScript{
		Name:    stringPtr(plan.Name),
		Source:  stringPtr(plan.Source),
		Enabled: client.Ptr(plan.Enabled.ValueBool()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the script", err)
		return
	}
	plan.WorkspaceID = state.WorkspaceID
	plan.fill(s)
	r.saveTestCases(ctx, &plan, state.TestCases, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *scriptResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state scriptModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	err := r.client.DeleteScript(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the script", err)
	}
}

func (r *scriptResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	workspace, parts, err := importID(req.ID, 2)
	if err != nil {
		resp.Diagnostics.AddError("Invalid import ID", "Import a script as [<workspace_id>/]<project_id>/<script_id>; "+err.Error()+".")
		return
	}
	setImportAttrs(ctx, r.client, resp, workspace, map[string]string{"project_id": parts[0], "id": parts[1]})
}
