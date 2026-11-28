package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework-validators/listvalidator"
	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/listdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*analyticsDashboardResource)(nil)
	_ resource.ResourceWithImportState = (*analyticsDashboardResource)(nil)
)

type analyticsDashboardResource struct{ client *client.Client }

func newAnalyticsDashboardResource() resource.Resource { return &analyticsDashboardResource{} }

type analyticsDashboardModel struct {
	ID        types.String `tfsdk:"id"`
	ProjectID types.String `tfsdk:"project_id"`
	Name      types.String `tfsdk:"name"`
	Tiles     types.List   `tfsdk:"tiles"`
	CreatedAt types.String `tfsdk:"created_at"`
}

type tileModel struct {
	InsightID types.String `tfsdk:"insight_id"`
	Width     types.Int64  `tfsdk:"width"`
}

var tileAttrTypes = map[string]attr.Type{"insight_id": types.StringType, "width": types.Int64Type}

func (m *analyticsDashboardModel) fill(ctx context.Context, d *client.Dashboard, diags *diag.Diagnostics) {
	m.ID = types.StringValue(d.ID)
	m.ProjectID = types.StringValue(d.ProjectID)
	m.Name = types.StringValue(d.Name)
	m.CreatedAt = types.StringValue(d.CreatedAt)
	tiles := make([]tileModel, 0, len(d.Tiles))
	for _, t := range d.Tiles {
		tiles = append(tiles, tileModel{InsightID: types.StringValue(t.InsightID), Width: types.Int64Value(t.Width)})
	}
	list, dg := types.ListValueFrom(ctx, types.ObjectType{AttrTypes: tileAttrTypes}, tiles)
	diags.Append(dg...)
	m.Tiles = list
}

func (m *analyticsDashboardModel) tiles(ctx context.Context, diags *diag.Diagnostics) []client.Tile {
	var tiles []tileModel
	diags.Append(m.Tiles.ElementsAs(ctx, &tiles, false)...)
	out := make([]client.Tile, 0, len(tiles))
	for _, t := range tiles {
		out = append(out, client.Tile{InsightID: t.InsightID.ValueString(), Width: t.Width.ValueInt64()})
	}
	return out
}

func (r *analyticsDashboardResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_analytics_dashboard"
}

func (r *analyticsDashboardResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	emptyTiles, _ := types.ListValue(types.ObjectType{AttrTypes: tileAttrTypes}, nil)
	resp.Schema = schema.Schema{
		MarkdownDescription: "A dashboard: saved insights laid out left to right on a 12-column grid. Needs an API key with `analytics:write`. " +
			"Destroying it keeps its insights.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The dashboard ID.", PlanModifiers: keep},
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project it belongs to; it needs an analytics site, so take it from `bizkit_analytics_site.<name>.project_id`. Changing it replaces the dashboard.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{Required: true, MarkdownDescription: "The display name.", Validators: []validator.String{trimmed()}},
			"tiles": schema.ListNestedAttribute{
				Optional: true, Computed: true, Default: listdefault.StaticValue(emptyTiles),
				MarkdownDescription: "Tiles in order, at most 20, each insight once. A row is as tall as its tallest tile.",
				Validators:          []validator.List{listvalidator.SizeAtMost(20)},
				NestedObject: schema.NestedAttributeObject{Attributes: map[string]schema.Attribute{
					"insight_id": schema.StringAttribute{Required: true, MarkdownDescription: "An insight of the dashboard's project."},
					"width": schema.Int64Attribute{
						Required: true, MarkdownDescription: "Columns of the 12-column grid: 4, 6, 8 or 12.",
						Validators: []validator.Int64{int64validator.OneOf(4, 6, 8, 12)},
					},
				}},
			},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When it was made (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *analyticsDashboardResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *analyticsDashboardResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan analyticsDashboardModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	d, err := r.client.CreateDashboard(ctx, client.CreateDashboard{
		ProjectID: plan.ProjectID.ValueString(),
		Name:      plan.Name.ValueString(),
		Tiles:     plan.tiles(ctx, &resp.Diagnostics),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the dashboard", err)
		return
	}
	plan.fill(ctx, d, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsDashboardResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state analyticsDashboardModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	d, err := r.client.GetDashboard(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the dashboard", err)
		return
	}
	state.fill(ctx, d, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *analyticsDashboardResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan analyticsDashboardModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	tiles := plan.tiles(ctx, &resp.Diagnostics)
	d, err := r.client.UpdateDashboard(ctx, plan.ID.ValueString(), client.UpdateDashboard{
		Name:  client.Ptr(plan.Name.ValueString()),
		Tiles: &tiles,
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the dashboard", err)
		return
	}
	plan.fill(ctx, d, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsDashboardResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state analyticsDashboardModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteDashboard(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the dashboard", err)
	}
}

func (r *analyticsDashboardResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
