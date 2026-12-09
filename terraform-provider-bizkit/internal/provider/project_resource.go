package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*projectResource)(nil)
	_ resource.ResourceWithImportState = (*projectResource)(nil)
)

type projectResource struct{ client *client.Client }

func newProjectResource() resource.Resource { return &projectResource{} }

type projectModel struct {
	ID          types.String `tfsdk:"id"`
	WorkspaceID types.String `tfsdk:"workspace_id"`
	Name        types.String `tfsdk:"name"`
	Slug        types.String `tfsdk:"slug"`
	CreatedAt   types.String `tfsdk:"created_at"`
}

func (m *projectModel) fill(p *client.Project) {
	m.ID = types.StringValue(p.ID)
	m.Name = types.StringValue(p.Name)
	m.Slug = types.StringValue(p.Slug)
	m.CreatedAt = types.StringValue(p.CreatedAt)
}

func (r *projectResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_project"
}

func (r *projectResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	resp.Schema = schema.Schema{
		MarkdownDescription: "A project in a workspace. Secrets, forms, feeds and scripts belong to a project. " +
			"The API lets only an admin session delete a project, never an API token, so `tofu destroy` " +
			"can't delete one with a token: it fails with a 403. Remove a project from the state with a `removed` block " +
			"(`lifecycle { destroy = false }`) and delete it in the web app.",
		Attributes: map[string]schema.Attribute{
			"id":           schema.StringAttribute{Computed: true, MarkdownDescription: "The project ID.", PlanModifiers: keep},
			"workspace_id": workspaceIDAttribute(),
			"name":         schema.StringAttribute{Required: true, MarkdownDescription: "The display name, 1 to 120 characters.", Validators: []validator.String{trimmed()}},
			"slug": schema.StringAttribute{
				Optional: true, Computed: true, PlanModifiers: keep,
				MarkdownDescription: "The URL-safe name: 2 to 48 lowercase letters, digits and dashes, starting with a letter, unique in the workspace. Made from the name when left out.",
			},
			"created_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When it was created (RFC 3339).", PlanModifiers: keep},
		},
	}
}

func (r *projectResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *projectResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan projectModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	workspace := resolveWorkspace(r.client, plan.WorkspaceID, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	p, err := r.client.CreateProject(ctx, workspace, client.CreateProject{Name: plan.Name.ValueString(), Slug: stringPtr(plan.Slug)})
	if err != nil {
		apiError(&resp.Diagnostics, "create the project", err)
		return
	}
	plan.WorkspaceID = types.StringValue(workspace)
	plan.fill(p)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *projectResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state projectModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	p, err := r.client.GetProject(ctx, state.WorkspaceID.ValueString(), state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the project", err)
		return
	}
	state.fill(p)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *projectResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state projectModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	in := client.UpdateProject{Name: stringPtr(plan.Name)}
	if !plan.Slug.IsUnknown() && !plan.Slug.Equal(state.Slug) {
		in.Slug = stringPtr(plan.Slug)
	}
	p, err := r.client.UpdateProject(ctx, state.WorkspaceID.ValueString(), state.ID.ValueString(), in)
	if err != nil {
		apiError(&resp.Diagnostics, "update the project", err)
		return
	}
	plan.WorkspaceID = state.WorkspaceID
	plan.fill(p)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *projectResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state projectModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteProject(ctx, state.WorkspaceID.ValueString(), state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the project", err)
	}
}

func (r *projectResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	workspace, parts, err := importID(req.ID, 1)
	if err != nil {
		resp.Diagnostics.AddError("Invalid import ID", "Import a project as [<workspace_id>/]<project_id>; "+err.Error()+".")
		return
	}
	setImportAttrs(ctx, r.client, resp, workspace, map[string]string{"id": parts[0]})
}
