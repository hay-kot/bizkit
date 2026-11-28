package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework-validators/listvalidator"
	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/int64default"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*analyticsFunnelResource)(nil)
	_ resource.ResourceWithImportState = (*analyticsFunnelResource)(nil)
)

type analyticsFunnelResource struct{ client *client.Client }

func newAnalyticsFunnelResource() resource.Resource { return &analyticsFunnelResource{} }

type analyticsFunnelModel struct {
	ID         types.String `tfsdk:"id"`
	ProjectID  types.String `tfsdk:"project_id"`
	Name       types.String `tfsdk:"name"`
	Steps      types.List   `tfsdk:"steps"`
	WindowDays types.Int64  `tfsdk:"window_days"`
	CreatedAt  types.String `tfsdk:"created_at"`
}

type stepModel struct {
	Kind  types.String `tfsdk:"kind"`
	Match types.String `tfsdk:"match"`
}

var stepAttrTypes = map[string]attr.Type{"kind": types.StringType, "match": types.StringType}

func (m *analyticsFunnelModel) fill(ctx context.Context, f *client.Funnel, diags *diag.Diagnostics) {
	m.ID = types.StringValue(f.ID)
	m.ProjectID = types.StringValue(f.ProjectID)
	m.Name = types.StringValue(f.Name)
	m.WindowDays = types.Int64Value(f.WindowDays)
	m.CreatedAt = types.StringValue(f.CreatedAt)
	steps := make([]stepModel, 0, len(f.Steps))
	for _, s := range f.Steps {
		steps = append(steps, stepModel{Kind: types.StringValue(s.Kind), Match: types.StringValue(s.Match)})
	}
	list, d := types.ListValueFrom(ctx, types.ObjectType{AttrTypes: stepAttrTypes}, steps)
	diags.Append(d...)
	m.Steps = list
}

func (m *analyticsFunnelModel) steps(ctx context.Context, diags *diag.Diagnostics) []client.Step {
	var steps []stepModel
	diags.Append(m.Steps.ElementsAs(ctx, &steps, false)...)
	out := make([]client.Step, 0, len(steps))
	for _, s := range steps {
		out = append(out, client.Step{Kind: s.Kind.ValueString(), Match: s.Match.ValueString()})
	}
	return out
}

func (r *analyticsFunnelResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_analytics_funnel"
}

func (r *analyticsFunnelResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A saved funnel: steps a visitor takes in order within a window. Needs an API key with `analytics:write`.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The funnel ID.", PlanModifiers: keep},
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project it belongs to; it needs an analytics site, so take it from `bizkit_analytics_site.<name>.project_id`. Changing it replaces the funnel.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{Required: true, MarkdownDescription: "The display name.", Validators: []validator.String{trimmed()}},
			"steps": schema.ListNestedAttribute{
				Required: true, MarkdownDescription: "2 to 8 steps, in order.",
				Validators: []validator.List{listvalidator.SizeBetween(2, 8)},
				NestedObject: schema.NestedAttributeObject{Attributes: map[string]schema.Attribute{
					"kind": schema.StringAttribute{
						Required: true, MarkdownDescription: "`page` for a pageview or `event` for a custom event.",
						Validators: []validator.String{stringvalidator.OneOf("page", "event")},
					},
					"match": schema.StringAttribute{
						Required: true, Validators: []validator.String{trimmed(), storedPath()},
						MarkdownDescription: "A page path (exact, or a prefix ending in `*`) or an event name. " +
							"Write paths percent-encoded and without `.` or `..` segments, as bizkit stores them.",
					},
				}},
			},
			"window_days": schema.Int64Attribute{
				Optional: true, Computed: true, Default: int64default.StaticInt64(7),
				Validators:          []validator.Int64{int64validator.Between(1, 90)},
				MarkdownDescription: "Days after the first step in which the rest must happen, 1 to 90. Defaults to 7.",
			},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When it was made (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *analyticsFunnelResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *analyticsFunnelResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan analyticsFunnelModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.CreateFunnel(ctx, client.CreateFunnel{
		ProjectID:  plan.ProjectID.ValueString(),
		Name:       plan.Name.ValueString(),
		Steps:      plan.steps(ctx, &resp.Diagnostics),
		WindowDays: client.Ptr(plan.WindowDays.ValueInt64()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the funnel", err)
		return
	}
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsFunnelResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state analyticsFunnelModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.GetFunnel(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the funnel", err)
		return
	}
	state.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *analyticsFunnelResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan analyticsFunnelModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	steps := plan.steps(ctx, &resp.Diagnostics)
	f, err := r.client.UpdateFunnel(ctx, plan.ID.ValueString(), client.UpdateFunnel{
		Name:       client.Ptr(plan.Name.ValueString()),
		Steps:      &steps,
		WindowDays: client.Ptr(plan.WindowDays.ValueInt64()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the funnel", err)
		return
	}
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsFunnelResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state analyticsFunnelModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteFunnel(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the funnel", err)
	}
}

func (r *analyticsFunnelResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
