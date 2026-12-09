package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/int64planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure      = (*feedResource)(nil)
	_ resource.ResourceWithImportState    = (*feedResource)(nil)
	_ resource.ResourceWithModifyPlan     = (*feedResource)(nil)
	_ resource.ResourceWithValidateConfig = (*feedResource)(nil)
)

type feedResource struct{ client *client.Client }

func newFeedResource() resource.Resource { return &feedResource{} }

func (r *feedResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_feed"
}

func (r *feedResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A feed that stores signed webhook deliveries as events. Senders post to `ingest_url`. " +
			"Rotating the ingest key is an API action and not an attribute here; `ingest_url` shows the current key after the next refresh.",
		Attributes: map[string]schema.Attribute{
			"id":           schema.StringAttribute{Computed: true, MarkdownDescription: "The feed ID.", PlanModifiers: keep},
			"workspace_id": workspaceIDAttribute(),
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project the feed belongs to. Changing it replaces the feed.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{
				Required: true, MarkdownDescription: "The display name, 1 to 120 characters.",
				Validators: []validator.String{trimmed()},
			},
			"enabled": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(true),
				MarkdownDescription: "A disabled feed answers 404 at its ingest URL and keeps its events. Defaults to `true`.",
			},
			"verifier": schema.SingleNestedAttribute{
				Required: true,
				MarkdownDescription: "How the feed verifies deliveries. Use `preset` with `secrets` for a known provider, " +
					"or `config` with a full verifier as JSON (`kind` is one of `none`, `static_token`, `hmac_body`, `hmac_template`, `ed25519`, `script`).",
				Attributes: map[string]schema.Attribute{
					"preset": schema.StringAttribute{
						Optional: true,
						MarkdownDescription: "A provider with a known signature scheme: `github`, `shopify`, `linear`, `sentry`, `stripe`, `slack`, " +
							"`standard_webhooks`, `gitlab_token`, `gitlab_signing` or `discord`. A preset also sets `event_id_from`.",
					},
					"secrets": schema.SetAttribute{
						ElementType: types.StringType, Optional: true,
						MarkdownDescription: "Names of project secrets that hold the key (for `discord`, the application's public key). " +
							"A delivery passes when any matches, so rotate by adding the new name first and removing the old one later.",
					},
					"config": schema.StringAttribute{
						Optional:            true,
						Validators:          []validator.String{jsonObject()},
						MarkdownDescription: "A full verifier config as a JSON object, such as `jsonencode({ kind = \"hmac_body\", ... })`. Keys the server fills in with defaults need not be written. The web UI can't edit a custom config, so manage it here or through the API.",
					},
				},
			},
			"event_id_from": schema.SingleNestedAttribute{
				Optional: true, Computed: true,
				MarkdownDescription: "Where the sender puts its own delivery ID, so the feed drops repeats. A preset sets it unless you do. " +
					"Set `{}` to store every delivery even when the preset names a source.",
				Attributes: map[string]schema.Attribute{
					"header": schema.StringAttribute{Optional: true, MarkdownDescription: "A request header, such as `X-GitHub-Delivery`."},
					"pointer": schema.StringAttribute{
						Optional: true, MarkdownDescription: "A JSON pointer into the body, such as `/id`.",
					},
				},
			},
			"max_body_bytes": schema.Int64Attribute{
				Optional: true, Computed: true,
				PlanModifiers:       []planmodifier.Int64{int64planmodifier.UseStateForUnknown()},
				Validators:          []validator.Int64{int64validator.Between(1, 8388608)},
				MarkdownDescription: "The largest accepted body in bytes, 1 to 8388608. The server picks 1 MiB when left out.",
			},
			"retention_days": schema.Int64Attribute{
				Optional: true, Validators: []validator.Int64{int64validator.Between(1, 365)},
				MarkdownDescription: "Delete events older than this many days, 1 to 365. Unset keeps them.",
			},
			"retention_count": schema.Int64Attribute{
				Optional: true, Validators: []validator.Int64{int64validator.Between(1, 1000000)},
				MarkdownDescription: "Keep only the newest this many events, 1 to 1000000. Unset keeps them all.",
			},
			"ingest_url": schema.StringAttribute{
				Computed: true, Sensitive: true, PlanModifiers: keep,
				MarkdownDescription: "Where senders post deliveries. Its key is a credential, so the value is sensitive.",
			},
			"created_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When it was created (RFC 3339).", PlanModifiers: keep},
		},
	}
}

func (r *feedResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *feedResource) ValidateConfig(ctx context.Context, req resource.ValidateConfigRequest, resp *resource.ValidateConfigResponse) {
	var verifier types.Object
	resp.Diagnostics.Append(req.Config.GetAttribute(ctx, path.Root("verifier"), &verifier)...)
	if verifier.IsNull() || verifier.IsUnknown() {
		return
	}
	var v verifierModel
	resp.Diagnostics.Append(verifier.As(ctx, &v, basicObjectOptions)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if msg := v.validate(); msg != "" {
		resp.Diagnostics.AddAttributeError(path.Root("verifier"), "Invalid verifier", msg)
	}
}

// ModifyPlan keeps the stored event_id_from while nothing that sets it
// changes. A preset fills it in on the server, so it can't be a static
// default, and the framework would otherwise mark it unknown on every
// change to another attribute.
func (r *feedResource) ModifyPlan(ctx context.Context, req resource.ModifyPlanRequest, resp *resource.ModifyPlanResponse) {
	if req.State.Raw.IsNull() || req.Plan.Raw.IsNull() {
		return
	}
	var plan, state feedModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() || !plan.EventIDFrom.IsUnknown() {
		return
	}
	if plan.Verifier.Equal(state.Verifier) {
		resp.Diagnostics.Append(resp.Plan.SetAttribute(ctx, path.Root("event_id_from"), state.EventIDFrom)...)
	}
}

func (r *feedResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan feedModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	workspace := resolveWorkspace(r.client, plan.WorkspaceID, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	var verifier verifierModel
	resp.Diagnostics.Append(plan.Verifier.As(ctx, &verifier, basicObjectOptions)...)
	source, _, clearSource := eventIDRequest(ctx, plan.EventIDFrom, &resp.Diagnostics)
	in := client.CreateFeed{
		Name:           plan.Name.ValueString(),
		Verifier:       verifier.request(ctx, &resp.Diagnostics),
		Enabled:        client.Ptr(plan.Enabled.ValueBool()),
		EventIDFrom:    source,
		MaxBodyBytes:   int64Ptr(plan.MaxBodyBytes),
		RetentionDays:  int64Ptr(plan.RetentionDays),
		RetentionCount: int64Ptr(plan.RetentionCount),
	}
	if resp.Diagnostics.HasError() {
		return
	}
	projectID := plan.ProjectID.ValueString()
	f, err := r.client.CreateFeed(ctx, workspace, projectID, in)
	if err != nil {
		apiError(&resp.Diagnostics, "create the feed", err)
		return
	}
	plan.WorkspaceID = types.StringValue(workspace)
	// State goes in first, so a failed clear below leaves the feed tracked
	// and the next apply retries it.
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
	if !clearSource || f.EventIDFrom == nil || resp.Diagnostics.HasError() {
		return
	}
	f, err = r.client.UpdateFeed(ctx, workspace, projectID, f.ID, client.UpdateFeed{EventIDFrom: client.Null[client.EventIDSource]()})
	if err != nil {
		apiError(&resp.Diagnostics, "clear the new feed's event ID source", err)
		return
	}
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *feedResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state feedModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.GetFeed(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the feed", err)
		return
	}
	state.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *feedResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state feedModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	in := client.UpdateFeed{
		Name:           stringPtr(plan.Name),
		Enabled:        client.Ptr(plan.Enabled.ValueBool()),
		MaxBodyBytes:   int64Ptr(plan.MaxBodyBytes),
		RetentionDays:  nullableInt64(plan.RetentionDays),
		RetentionCount: nullableInt64(plan.RetentionCount),
	}
	if !plan.Verifier.Equal(state.Verifier) {
		var verifier verifierModel
		resp.Diagnostics.Append(plan.Verifier.As(ctx, &verifier, basicObjectOptions)...)
		in.Verifier = verifier.request(ctx, &resp.Diagnostics)
	}
	source, set, clearSource := eventIDRequest(ctx, plan.EventIDFrom, &resp.Diagnostics)
	switch {
	case !set:
	case clearSource:
		in.EventIDFrom = client.Null[client.EventIDSource]()
	default:
		in.EventIDFrom = client.Value(*source)
	}
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.UpdateFeed(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString(), in)
	if err != nil {
		apiError(&resp.Diagnostics, "update the feed", err)
		return
	}
	plan.WorkspaceID = state.WorkspaceID
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *feedResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state feedModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	err := r.client.DeleteFeed(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the feed", err)
	}
}

func (r *feedResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	workspace, parts, err := importID(req.ID, 2)
	if err != nil {
		resp.Diagnostics.AddError("Invalid import ID", "Import a feed as [<workspace_id>/]<project_id>/<feed_id>; "+err.Error()+".")
		return
	}
	setImportAttrs(ctx, r.client, resp, workspace, map[string]string{"project_id": parts[0], "id": parts[1]})
}
