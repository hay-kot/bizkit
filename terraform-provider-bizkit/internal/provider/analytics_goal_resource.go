package provider

import (
	"context"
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
	_ resource.ResourceWithConfigure   = (*analyticsGoalResource)(nil)
	_ resource.ResourceWithImportState = (*analyticsGoalResource)(nil)
)

type analyticsGoalResource struct{ client *client.Client }

func newAnalyticsGoalResource() resource.Resource { return &analyticsGoalResource{} }

type analyticsGoalModel struct {
	ID        types.String `tfsdk:"id"`
	ProjectID types.String `tfsdk:"project_id"`
	Name      types.String `tfsdk:"name"`
	Kind      types.String `tfsdk:"kind"`
	Match     types.String `tfsdk:"match"`
	CreatedAt types.String `tfsdk:"created_at"`
}

func (m *analyticsGoalModel) fill(g *client.Goal) {
	m.ID = types.StringValue(g.ID)
	m.ProjectID = types.StringValue(g.ProjectID)
	m.Name = types.StringValue(g.Name)
	m.Kind = types.StringValue(g.Kind)
	m.Match = types.StringValue(g.Match)
	m.CreatedAt = types.StringValue(g.CreatedAt)
}

func (r *analyticsGoalResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_analytics_goal"
}

func (r *analyticsGoalResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	replace := []planmodifier.String{stringplanmodifier.RequiresReplace()}
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A page or event that counts as a conversion. Needs an API key with `analytics:admin`. " +
			"The API can't change a goal, so changing any field replaces it. A mailing sequence that names the goal by `id` " +
			"loses it on replace.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The goal ID.", PlanModifiers: keep},
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project it belongs to; it needs an analytics site, so take it from `bizkit_analytics_site.<name>.project_id`. Changing it replaces the goal.", PlanModifiers: replace,
			},
			"name": schema.StringAttribute{
				Required: true, MarkdownDescription: "The display name.", PlanModifiers: replace,
				Validators: []validator.String{trimmed()},
			},
			"kind": schema.StringAttribute{
				Required: true, MarkdownDescription: "What it matches: `page` or `event`.", PlanModifiers: replace,
				Validators: []validator.String{stringvalidator.OneOf("page", "event")},
			},
			"match": schema.StringAttribute{
				Required: true, PlanModifiers: replace, Validators: []validator.String{trimmed(), storedPath()},
				MarkdownDescription: "A page path starting with `/` (`/signup/done`) or an event name (`signup_completed`).",
			},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When it was created (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *analyticsGoalResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *analyticsGoalResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan analyticsGoalModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	g, err := r.client.CreateGoal(ctx, client.CreateGoal{
		ProjectID: plan.ProjectID.ValueString(),
		Name:      plan.Name.ValueString(),
		Kind:      plan.Kind.ValueString(),
		Match:     plan.Match.ValueString(),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the goal", err)
		return
	}
	plan.fill(g)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsGoalResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state analyticsGoalModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	g, err := r.client.GetGoal(ctx, state.ProjectID.ValueString(), state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the goal", err)
		return
	}
	state.fill(g)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

// Update never runs: every attribute a user sets replaces the goal.
func (r *analyticsGoalResource) Update(_ context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	resp.State.Raw = req.Plan.Raw
}

func (r *analyticsGoalResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state analyticsGoalModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteGoal(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the goal", err)
	}
}

// ImportState takes <project_id>/<goal_id>, because goals are only listed
// per project.
func (r *analyticsGoalResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	projectID, goalID, ok := strings.Cut(req.ID, "/")
	if !ok || projectID == "" || goalID == "" {
		resp.Diagnostics.AddError("Invalid import ID", "Use <project_id>/<goal_id>, got "+req.ID+".")
		return
	}
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("project_id"), projectID)...)
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("id"), goalID)...)
}
