package provider

import (
	"context"
	"encoding/json"

	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/diag"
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
	_ resource.ResourceWithConfigure   = (*analyticsInsightResource)(nil)
	_ resource.ResourceWithImportState = (*analyticsInsightResource)(nil)
)

type analyticsInsightResource struct{ client *client.Client }

func newAnalyticsInsightResource() resource.Resource { return &analyticsInsightResource{} }

type analyticsInsightModel struct {
	ID        types.String `tfsdk:"id"`
	ProjectID types.String `tfsdk:"project_id"`
	Name      types.String `tfsdk:"name"`
	Query     types.String `tfsdk:"query"`
	Range     types.String `tfsdk:"range"`
	Display   types.String `tfsdk:"display"`
	CreatedAt types.String `tfsdk:"created_at"`
}

func (m *analyticsInsightModel) fill(i *client.Insight, diags *diag.Diagnostics) {
	m.ID = types.StringValue(i.ID)
	m.ProjectID = types.StringValue(i.ProjectID)
	m.Name = types.StringValue(i.Name)
	m.Query = sameJSON(m.Query, i.Query, diags)
	m.Range = types.StringValue(i.Range)
	m.Display = types.StringValue(i.Display)
	m.CreatedAt = types.StringValue(i.CreatedAt)
}

func (r *analyticsInsightResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_analytics_insight"
}

func (r *analyticsInsightResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A saved insight: one typed analytics query with how it opens and draws. Needs an API key with `analytics:write`. " +
			"Destroying an insight takes it off every dashboard.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The insight ID.", PlanModifiers: keep},
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project it belongs to; it needs an analytics site, so take it from `bizkit_analytics_site.<name>.project_id`. Changing it replaces the insight.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{Required: true, MarkdownDescription: "The display name.", Validators: []validator.String{trimmed()}},
			"query": schema.StringAttribute{
				Required: true, Validators: []validator.String{jsonObject()},
				MarkdownDescription: "The `InsightQuery` as JSON, usually `jsonencode({...})`: `kind` (`events` or `people`), " +
					"`event`, `filters`, `measure`, `breakdown` and `interval` (`hour`, `day`, `week` or `month`; left out, the range picks it). Key order, null fields and empty lists don't cause a diff.",
			},
			"range": schema.StringAttribute{
				Optional: true, Computed: true, Default: stringdefault.StaticString("30d"),
				Validators:          []validator.String{stringvalidator.OneOf("today", "7d", "30d", "90d", "month", "last-month")},
				MarkdownDescription: "The range it opens with, ending today: `today`, `7d`, `30d`, `90d`, `month` or `last-month`. Defaults to `30d`.",
			},
			"display": schema.StringAttribute{
				Optional: true, Computed: true, Default: stringdefault.StaticString("auto"),
				Validators: []validator.String{stringvalidator.OneOf("auto", "line", "bar", "number")},
				MarkdownDescription: "How it draws: `auto`, `line`, `bar` or `number`. A choice the result can't show draws as `auto`. " +
					"Defaults to `auto`.",
			},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When it was made (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *analyticsInsightResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *analyticsInsightResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan analyticsInsightModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	i, err := r.client.CreateInsight(ctx, client.CreateInsight{
		ProjectID: plan.ProjectID.ValueString(),
		Name:      plan.Name.ValueString(),
		Query:     json.RawMessage(plan.Query.ValueString()),
		Range:     client.Ptr(plan.Range.ValueString()),
		Display:   client.Ptr(plan.Display.ValueString()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the insight", err)
		return
	}
	plan.fill(i, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsInsightResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state analyticsInsightModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	i, err := r.client.GetInsight(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the insight", err)
		return
	}
	state.fill(i, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *analyticsInsightResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan analyticsInsightModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	i, err := r.client.UpdateInsight(ctx, plan.ID.ValueString(), client.UpdateInsight{
		Name:    client.Ptr(plan.Name.ValueString()),
		Query:   json.RawMessage(plan.Query.ValueString()),
		Range:   client.Ptr(plan.Range.ValueString()),
		Display: client.Ptr(plan.Display.ValueString()),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the insight", err)
		return
	}
	plan.fill(i, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsInsightResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state analyticsInsightModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteInsight(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the insight", err)
	}
}

func (r *analyticsInsightResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
