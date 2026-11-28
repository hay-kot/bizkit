package provider

import (
	"context"
	"errors"
	"net/http"

	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/setdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*analyticsSiteResource)(nil)
	_ resource.ResourceWithImportState = (*analyticsSiteResource)(nil)
)

type analyticsSiteResource struct{ client *client.Client }

func newAnalyticsSiteResource() resource.Resource { return &analyticsSiteResource{} }

type analyticsSiteModel struct {
	ID           types.String `tfsdk:"id"`
	ProjectID    types.String `tfsdk:"project_id"`
	Hostnames    types.Set    `tfsdk:"hostnames"`
	IdentityMode types.String `tfsdk:"identity_mode"`
	Key          types.String `tfsdk:"key"`
	Snippet      types.String `tfsdk:"snippet"`
	CreatedAt    types.String `tfsdk:"created_at"`
}

func (m *analyticsSiteModel) fill(ctx context.Context, s *client.Site, diags *diag.Diagnostics) {
	m.ID = types.StringValue(s.ProjectID)
	m.ProjectID = types.StringValue(s.ProjectID)
	m.Hostnames = setOf(ctx, s.Hostnames, diags)
	m.IdentityMode = types.StringValue(s.IdentityMode)
	m.Key = types.StringValue(s.Key)
	m.Snippet = types.StringValue(s.Snippet)
	m.CreatedAt = types.StringValue(s.CreatedAt)
}

func (r *analyticsSiteResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_analytics_site"
}

func (r *analyticsSiteResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	emptySet, _ := types.SetValue(types.StringType, nil)
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "Turns analytics on for a project and sets what its snippet may do. Needs an API key with `analytics:admin`. " +
			"The API can't turn analytics off, so destroying this resource only removes it from state: the site and its events stay, " +
			"and creating it again fails until you import it.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{
				Computed: true, MarkdownDescription: "The project ID, as the site has no ID of its own.",
				PlanModifiers: keep,
			},
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project. Changing it replaces the site.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"hostnames": schema.SetAttribute{
				ElementType: types.StringType, Optional: true, Computed: true, Default: setdefault.StaticValue(emptySet),
				Validators:          []validator.Set{lowercaseElements(), hostnamePattern()},
				MarkdownDescription: "Hostnames the snippet may send from, exact or `*.example.com`, in lower case. Empty allows any host.",
			},
			"identity_mode": schema.StringAttribute{
				Optional: true, Computed: true, Default: stringdefault.StaticString("cookieless"),
				Validators: []validator.String{stringvalidator.OneOf("cookieless", "after_identify", "always")},
				MarkdownDescription: "What the snippet may store in a visitor's browser: `cookieless` (nothing), " +
					"`after_identify` (an anonymous ID once the site calls `identify`) or `always`. Defaults to `cookieless`.",
			},
			"key": schema.StringAttribute{
				Computed: true, MarkdownDescription: "The public key in the snippet tag.", PlanModifiers: keep,
			},
			"snippet": schema.StringAttribute{
				Computed: true, MarkdownDescription: "The `<script>` tag to add to every page.", PlanModifiers: keep,
			},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When analytics was turned on (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *analyticsSiteResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *analyticsSiteResource) settings(ctx context.Context, plan analyticsSiteModel, diags *diag.Diagnostics) client.UpdateSite {
	hosts := stringSet(ctx, plan.Hostnames, diags)
	return client.UpdateSite{
		ProjectID:    plan.ProjectID.ValueString(),
		Hostnames:    &hosts,
		IdentityMode: client.Ptr(plan.IdentityMode.ValueString()),
	}
}

func (r *analyticsSiteResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan analyticsSiteModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	_, err := r.client.CreateSite(ctx, client.CreateSite{ProjectID: plan.ProjectID.ValueString()})
	var apiErr *client.APIError
	if errors.As(err, &apiErr) && apiErr.Status == http.StatusConflict {
		resp.Diagnostics.AddAttributeError(path.Root("project_id"), "Analytics is already on",
			"The project already has an analytics site, which the API can't delete. Import it instead: "+
				"tofu import <address> "+plan.ProjectID.ValueString())
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "turn analytics on", err)
		return
	}
	s, err := r.client.UpdateSite(ctx, r.settings(ctx, plan, &resp.Diagnostics))
	if err != nil {
		// No state on purpose: a tainted site would be replaced, and the
		// create of that replace is a 409, as the API can't delete it.
		resp.Diagnostics.AddError("Couldn't set the analytics site settings",
			err.Error()+"\n\nAnalytics is on for the project now. Fix the settings, then import the site: "+
				"tofu import <address> "+plan.ProjectID.ValueString())
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsSiteResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state analyticsSiteModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetSite(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the analytics site", err)
		return
	}
	state.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *analyticsSiteResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan analyticsSiteModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.UpdateSite(ctx, r.settings(ctx, plan, &resp.Diagnostics))
	if err != nil {
		apiError(&resp.Diagnostics, "update the analytics site", err)
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *analyticsSiteResource) Delete(_ context.Context, _ resource.DeleteRequest, resp *resource.DeleteResponse) {
	resp.Diagnostics.AddWarning("Analytics stays on",
		"The API can't turn analytics off, so the site and its events stay. It is only removed from state.")
}

func (r *analyticsSiteResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
