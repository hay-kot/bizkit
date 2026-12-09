package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework-validators/stringvalidator"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/int64default"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/listdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*formResource)(nil)
	_ resource.ResourceWithImportState = (*formResource)(nil)
)

type formResource struct{ client *client.Client }

func newFormResource() resource.Resource { return &formResource{} }

func (r *formResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_form"
}

func (r *formResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	emptyStrings, _ := types.ListValue(types.StringType, nil)
	emptyFields, _ := types.ListValue(fieldObjectType, nil)
	resp.Schema = schema.Schema{
		MarkdownDescription: "A form that collects submissions from a site. Sites post to `endpoint`.",
		Attributes: map[string]schema.Attribute{
			"id":           schema.StringAttribute{Computed: true, MarkdownDescription: "The form ID.", PlanModifiers: keep},
			"workspace_id": workspaceIDAttribute(),
			"project_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The project the form belongs to. Changing it replaces the form.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{
				Required: true, MarkdownDescription: "The display name, 1 to 120 characters.",
				Validators: []validator.String{trimmed()},
			},
			"enabled": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(true),
				MarkdownDescription: "A disabled form answers 404 to submissions. Defaults to `true`.",
			},
			"fields": schema.ListNestedAttribute{
				Optional: true, Computed: true, Default: listdefault.StaticValue(emptyFields),
				MarkdownDescription: "The accepted fields, at most 50. Empty keeps every field a submission carries.",
				NestedObject: schema.NestedAttributeObject{Attributes: map[string]schema.Attribute{
					"name": schema.StringAttribute{
						Required:            true,
						MarkdownDescription: "The input's `name`: 1 to 64 of `a-z`, `A-Z`, `0-9`, `_` and `-`, not starting with `_` and not `altcha`, unique in the form.",
					},
					"kind": schema.StringAttribute{
						Required: true, MarkdownDescription: "One of `text`, `email`, `url`, `number`, `choice`.",
						Validators: []validator.String{stringvalidator.OneOf("text", "email", "url", "number", "choice")},
					},
					"label": schema.StringAttribute{Optional: true, MarkdownDescription: "A label for the UI; the name when unset.", Validators: []validator.String{trimmed()}},
					"required": schema.BoolAttribute{
						Optional: true, Computed: true, Default: booldefault.StaticBool(false),
						MarkdownDescription: "A non-blank value is needed. Defaults to `false`.",
					},
					"max_length": schema.Int64Attribute{
						Optional: true, MarkdownDescription: "The longest value, 1 to 10000 characters. 10000 when unset.",
						Validators: []validator.Int64{int64validator.Between(1, 10000)},
					},
					"options": schema.ListAttribute{
						ElementType: types.StringType, Optional: true, Computed: true, Default: listdefault.StaticValue(emptyStrings),
						MarkdownDescription: "The allowed values of a `choice` field, 1 to 50 of them.",
					},
					"multiple": schema.BoolAttribute{
						Optional: true, Computed: true, Default: booldefault.StaticBool(false),
						MarkdownDescription: "A `choice` field takes several values. Defaults to `false`.",
					},
				}},
			},
			"bot_check": schema.StringAttribute{
				Optional: true, Computed: true, Default: stringdefault.StaticString("honeypot"),
				MarkdownDescription: "`honeypot` or `challenge` (ALTCHA proof of work). Defaults to `honeypot`.",
				Validators:          []validator.String{stringvalidator.OneOf("honeypot", "challenge")},
			},
			"min_fill_ms": schema.Int64Attribute{
				Optional: true, Computed: true, Default: int64default.StaticInt64(2000),
				MarkdownDescription: "With `challenge`: the least time in ms between loading the challenge and submitting, at most 600000. Defaults to 2000.",
				Validators:          []validator.Int64{int64validator.Between(0, 600000)},
			},
			"redirect_url": schema.StringAttribute{
				Optional:            true,
				MarkdownDescription: "Where a browser goes after a plain form post, written as bizkit stores URLs (a bare origin ends in `/`). Unset shows a thank-you page.",
				Validators:          []validator.String{canonicalURL()},
			},
			"public_key": schema.StringAttribute{Computed: true, MarkdownDescription: "The random key in the form's public URL.", PlanModifiers: keep},
			"endpoint":   schema.StringAttribute{Computed: true, MarkdownDescription: "The URL sites post to.", PlanModifiers: keep},
			"challenge_url": schema.StringAttribute{
				Computed: true, MarkdownDescription: "The URL the ALTCHA widget loads its challenge from.", PlanModifiers: keep,
			},
			"created_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When it was created (RFC 3339).", PlanModifiers: keep},
		},
	}
}

func (r *formResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *formResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan formModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	workspace := resolveWorkspace(r.client, plan.WorkspaceID, &resp.Diagnostics)
	in := client.CreateForm{
		Name:        plan.Name.ValueString(),
		Enabled:     client.Ptr(plan.Enabled.ValueBool()),
		Fields:      fieldDefs(ctx, plan.Fields, &resp.Diagnostics),
		BotCheck:    stringPtr(plan.BotCheck),
		MinFillMs:   int64Ptr(plan.MinFillMs),
		RedirectURL: stringPtr(plan.RedirectURL),
	}
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.CreateForm(ctx, workspace, plan.ProjectID.ValueString(), in)
	if err != nil {
		apiError(&resp.Diagnostics, "create the form", err)
		return
	}
	plan.WorkspaceID = types.StringValue(workspace)
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *formResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state formModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.GetForm(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the form", err)
		return
	}
	state.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *formResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state formModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	fields := fieldDefs(ctx, plan.Fields, &resp.Diagnostics)
	in := client.UpdateForm{
		Name:        stringPtr(plan.Name),
		Enabled:     client.Ptr(plan.Enabled.ValueBool()),
		Fields:      &fields,
		BotCheck:    stringPtr(plan.BotCheck),
		MinFillMs:   int64Ptr(plan.MinFillMs),
		RedirectURL: stringPtr(plan.RedirectURL),
	}
	// An empty text removes the redirect; a null would leave it as it is.
	if plan.RedirectURL.IsNull() && !state.RedirectURL.IsNull() {
		in.RedirectURL = client.Ptr("")
	}
	if resp.Diagnostics.HasError() {
		return
	}
	f, err := r.client.UpdateForm(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString(), in)
	if err != nil {
		apiError(&resp.Diagnostics, "update the form", err)
		return
	}
	plan.WorkspaceID = state.WorkspaceID
	plan.fill(ctx, f, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *formResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state formModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	err := r.client.DeleteForm(ctx, state.WorkspaceID.ValueString(), state.ProjectID.ValueString(), state.ID.ValueString())
	if err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the form", err)
	}
}

func (r *formResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	workspace, parts, err := importID(req.ID, 2)
	if err != nil {
		resp.Diagnostics.AddError("Invalid import ID", "Import a form as [<workspace_id>/]<project_id>/<form_id>; "+err.Error()+".")
		return
	}
	setImportAttrs(ctx, r.client, resp, workspace, map[string]string{"project_id": parts[0], "id": parts[1]})
}
