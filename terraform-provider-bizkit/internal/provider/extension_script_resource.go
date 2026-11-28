package provider

import (
	"context"
	"encoding/json"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/booldefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/boolplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/setdefault"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

var (
	_ resource.ResourceWithConfigure   = (*extensionScriptResource)(nil)
	_ resource.ResourceWithImportState = (*extensionScriptResource)(nil)
)

type extensionScriptResource struct{ client *client.Client }

func newExtensionScriptResource() resource.Resource { return &extensionScriptResource{} }

type extensionScriptModel struct {
	ID        types.String `tfsdk:"id"`
	ProjectID types.String `tfsdk:"project_id"`
	Hook      types.String `tfsdk:"hook"`
	Name      types.String `tfsdk:"name"`
	Source    types.String `tfsdk:"source"`
	Enabled   types.Bool   `tfsdk:"enabled"`
	TargetIDs types.Set    `tfsdk:"target_ids"`
	Tests     types.String `tfsdk:"tests"`
	Sync      types.Bool   `tfsdk:"sync"`
	Available types.Bool   `tfsdk:"available"`
	CreatedAt types.String `tfsdk:"created_at"`
}

func (m *extensionScriptModel) fill(ctx context.Context, s *client.Script, diags *diag.Diagnostics) {
	m.ID = types.StringValue(s.ID)
	m.ProjectID = types.StringValue(s.ProjectID)
	m.Hook = types.StringValue(s.Hook)
	m.Name = types.StringValue(s.Name)
	m.Source = types.StringValue(s.Source)
	m.Enabled = types.BoolValue(s.Enabled)
	targets := make([]string, 0, len(s.Targets))
	for _, t := range s.Targets {
		targets = append(targets, t.ID)
	}
	m.TargetIDs = setOf(ctx, targets, diags)
	tests := s.Tests
	if len(tests) == 0 {
		tests = json.RawMessage("[]")
	}
	m.Tests = sameTests(m.Tests, tests, diags)
	m.Sync = types.BoolValue(s.Sync)
	m.Available = types.BoolValue(s.Available)
	m.CreatedAt = types.StringValue(s.CreatedAt)
}

// tests gives the planned test cases, or nil to leave them to the server.
func (m *extensionScriptModel) tests() json.RawMessage {
	if m.Tests.IsNull() || m.Tests.IsUnknown() {
		return nil
	}
	return json.RawMessage(m.Tests.ValueString())
}

func (r *extensionScriptResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_extension_script"
}

func (r *extensionScriptResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	keepBool := []planmodifier.Bool{boolplanmodifier.UseStateForUnknown()}
	replace := []planmodifier.String{stringplanmodifier.RequiresReplace()}
	emptySet, _ := types.SetValue(types.StringType, nil)
	resp.Schema = schema.Schema{
		MarkdownDescription: "A workspace script that runs at a hook point, such as `forms.submission_created`. " +
			"Needs an API key with `extensions:admin`. A sync point takes one script per entity: " +
			"a second script naming the same entity, or a second one for every entity, fails with a 409.",
		Attributes: map[string]schema.Attribute{
			"id":         schema.StringAttribute{Computed: true, MarkdownDescription: "The script ID.", PlanModifiers: keep},
			"project_id": schema.StringAttribute{Required: true, MarkdownDescription: "The project it belongs to. Changing it replaces the script.", PlanModifiers: replace},
			"hook": schema.StringAttribute{
				Required: true, PlanModifiers: replace,
				MarkdownDescription: "The hook point ID, such as `forms.pre_validate`. Changing it replaces the script.",
			},
			"name":   schema.StringAttribute{Required: true, MarkdownDescription: "The display name.", Validators: []validator.String{trimmed()}},
			"source": schema.StringAttribute{Required: true, MarkdownDescription: "An ES module whose default export runs, at most 64 KiB. `file()` reads it from a file."},
			"enabled": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(true),
				MarkdownDescription: "Whether it runs. Defaults to `true`.",
			},
			"target_ids": schema.SetAttribute{
				ElementType: types.StringType, Optional: true, Computed: true, Default: setdefault.StaticValue(emptySet),
				Validators:          []validator.Set{lowercaseElements()},
				MarkdownDescription: "The entities of the point's target kind it runs for, such as form IDs, at most 100. Empty: every entity of the kind.",
			},
			"tests": schema.StringAttribute{
				Optional: true, Computed: true, PlanModifiers: keep,
				Validators: []validator.String{jsonArray()},
				MarkdownDescription: "Saved test cases as a JSON array of `{name, input, expect}`, at most 20, such as `jsonencode([...])`. " +
					"Unset on create, the server adds one case on the point's sample input.",
			},
			"sync":      schema.BoolAttribute{Computed: true, MarkdownDescription: "Whether the point runs inside the request.", PlanModifiers: keepBool},
			"available": schema.BoolAttribute{Computed: true, MarkdownDescription: "Whether the point exists in this build; a script for a missing point never runs.", PlanModifiers: keepBool},
			"created_at": schema.StringAttribute{
				Computed: true, MarkdownDescription: "When it was made (RFC 3339).", PlanModifiers: keep,
			},
		},
	}
}

func (r *extensionScriptResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *extensionScriptResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan extensionScriptModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.CreateScript(ctx, client.CreateScript{
		ProjectID: plan.ProjectID.ValueString(),
		Hook:      plan.Hook.ValueString(),
		Name:      plan.Name.ValueString(),
		Source:    plan.Source.ValueString(),
		Enabled:   client.Ptr(plan.Enabled.ValueBool()),
		TargetIDs: stringSet(ctx, plan.TargetIDs, &resp.Diagnostics),
		Tests:     plan.tests(),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the script", err)
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *extensionScriptResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state extensionScriptModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetScript(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the script", err)
		return
	}
	state.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *extensionScriptResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan extensionScriptModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	targets := stringSet(ctx, plan.TargetIDs, &resp.Diagnostics)
	s, err := r.client.UpdateScript(ctx, plan.ID.ValueString(), client.UpdateScript{
		Name:      client.Ptr(plan.Name.ValueString()),
		Source:    client.Ptr(plan.Source.ValueString()),
		Enabled:   client.Ptr(plan.Enabled.ValueBool()),
		TargetIDs: &targets,
		Tests:     plan.tests(),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the script", err)
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *extensionScriptResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state extensionScriptModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteScript(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the script", err)
	}
}

func (r *extensionScriptResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
