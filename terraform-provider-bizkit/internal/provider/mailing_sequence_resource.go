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
	_ resource.ResourceWithConfigure   = (*mailingSequenceResource)(nil)
	_ resource.ResourceWithImportState = (*mailingSequenceResource)(nil)
)

type mailingSequenceResource struct{ client *client.Client }

func newMailingSequenceResource() resource.Resource { return &mailingSequenceResource{} }

type mailingSequenceModel struct {
	ID             types.String `tfsdk:"id"`
	ListID         types.String `tfsdk:"list_id"`
	Name           types.String `tfsdk:"name"`
	Trigger        types.String `tfsdk:"trigger"`
	Enabled        types.Bool   `tfsdk:"enabled"`
	Tracking       types.Bool   `tfsdk:"tracking"`
	GoalID         types.String `tfsdk:"goal_id"`
	GoalWindowDays types.Int64  `tfsdk:"goal_window_days"`
	Steps          types.List   `tfsdk:"steps"`
	CreatedAt      types.String `tfsdk:"created_at"`
}

type sequenceStepModel struct {
	DelayHours types.Int64  `tfsdk:"delay_hours"`
	Subject    types.String `tfsdk:"subject"`
	BodyMD     types.String `tfsdk:"body_md"`
}

var sequenceStepType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"delay_hours": types.Int64Type,
	"subject":     types.StringType,
	"body_md":     types.StringType,
}}

func (m *mailingSequenceModel) fill(ctx context.Context, s *client.Sequence, diags *diag.Diagnostics) {
	m.ID = types.StringValue(s.ID)
	m.ListID = types.StringValue(s.ListID)
	m.Name = types.StringValue(s.Name)
	m.Trigger = types.StringValue(s.Trigger)
	m.Enabled = types.BoolValue(s.Enabled)
	m.Tracking = types.BoolValue(s.Tracking)
	m.GoalID = types.StringPointerValue(s.GoalID)
	m.GoalWindowDays = types.Int64Value(s.GoalWindowDays)
	m.CreatedAt = types.StringValue(s.CreatedAt)
	steps := make([]sequenceStepModel, 0, len(s.Steps))
	for _, step := range s.Steps {
		steps = append(steps, sequenceStepModel{
			DelayHours: types.Int64Value(step.DelayHours),
			Subject:    types.StringValue(step.Subject),
			BodyMD:     types.StringValue(step.BodyMD),
		})
	}
	list, d := types.ListValueFrom(ctx, sequenceStepType, steps)
	diags.Append(d...)
	m.Steps = list
}

// steps turns the planned steps into the API's, giving step n the ID of
// live step n so runs keep their place and never get a step twice.
func (m *mailingSequenceModel) steps(ctx context.Context, live []client.SequenceStep, diags *diag.Diagnostics) []client.StepInput {
	var planned []sequenceStepModel
	diags.Append(m.Steps.ElementsAs(ctx, &planned, false)...)
	out := make([]client.StepInput, 0, len(planned))
	for i, s := range planned {
		step := client.StepInput{
			DelayHours: s.DelayHours.ValueInt64(),
			Subject:    s.Subject.ValueString(),
			BodyMD:     s.BodyMD.ValueString(),
		}
		if i < len(live) {
			step.ID = client.Ptr(live[i].ID)
		}
		out = append(out, step)
	}
	return out
}

func (r *mailingSequenceResource) Metadata(_ context.Context, req resource.MetadataRequest, resp *resource.MetadataResponse) {
	resp.TypeName = req.ProviderTypeName + "_mailing_sequence"
}

func (r *mailingSequenceResource) Schema(_ context.Context, _ resource.SchemaRequest, resp *resource.SchemaResponse) {
	keep := []planmodifier.String{stringplanmodifier.UseStateForUnknown()}
	noSteps, _ := types.ListValue(sequenceStepType, nil)
	resp.Schema = schema.Schema{
		MarkdownDescription: "A mailing sequence: steps mailed to each enrolled contact of a list, each after a delay. " +
			"Needs an API key with `mailing:write`.\n\n" +
			"Steps are matched to the live ones by position: an update keeps step *n*'s identity, so a run never gets a step twice. " +
			"Add new steps at the end. A step inserted before others takes over the identity of the step that was there, " +
			"so runs that already passed that position skip it. Removing steps from the end deletes them.",
		Attributes: map[string]schema.Attribute{
			"id": schema.StringAttribute{Computed: true, MarkdownDescription: "The sequence ID.", PlanModifiers: keep},
			"list_id": schema.StringAttribute{
				Required: true, MarkdownDescription: "The list whose contacts it mails. Changing it replaces the sequence.",
				PlanModifiers: []planmodifier.String{stringplanmodifier.RequiresReplace()},
			},
			"name": schema.StringAttribute{Required: true, MarkdownDescription: "The name, for the team.", Validators: []validator.String{trimmed()}},
			"trigger": schema.StringAttribute{
				Required: true, Validators: []validator.String{stringvalidator.OneOf("on_join", "manual")},
				MarkdownDescription: "`on_join` enrolls contacts when they subscribe; `manual` only through the API or the UI.",
			},
			"enabled": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(true),
				MarkdownDescription: "Whether new contacts enroll. Running enrollments go on either way. Defaults to `true`.",
			},
			"tracking": schema.BoolAttribute{
				Optional: true, Computed: true, Default: booldefault.StaticBool(false),
				MarkdownDescription: "Whether step mails track opens and clicks. Defaults to `false`.",
			},
			"goal_id": schema.StringAttribute{
				Optional: true,
				MarkdownDescription: "An analytics goal of the list's project that counts as converting, such as `bizkit_analytics_goal.<name>.id`. " +
					"Changing or removing it deletes the conversions recorded so far.",
			},
			"goal_window_days": schema.Int64Attribute{
				Optional: true, Computed: true, Default: int64default.StaticInt64(30),
				Validators:          []validator.Int64{int64validator.Between(1, 90)},
				MarkdownDescription: "Days after a run starts that the goal counts, 1 to 90. Defaults to 30.",
			},
			"steps": schema.ListNestedAttribute{
				Optional: true, Computed: true, Default: listdefault.StaticValue(noSteps),
				MarkdownDescription: "The steps in order, at most 20.",
				Validators:          []validator.List{listvalidator.SizeAtMost(20)},
				NestedObject: schema.NestedAttributeObject{Attributes: map[string]schema.Attribute{
					"delay_hours": schema.Int64Attribute{
						Required: true, Validators: []validator.Int64{int64validator.Between(0, 8760)},
						MarkdownDescription: "Hours after the previous step (or the enrollment, for the first), 0 to 8760.",
					},
					"subject": schema.StringAttribute{
						Required: true, MarkdownDescription: "The mail's subject.",
						Validators: []validator.String{trimmed(), stringvalidator.RegexMatches(nonBlank, "must not be blank")},
					},
					"body_md": schema.StringAttribute{
						Optional: true, Computed: true, Default: stringdefault.StaticString(""),
						MarkdownDescription: "The body in Markdown. `{{ name }}`, `{{ email }}` and `{{ attr.<key> }}` fill in per contact.",
					},
				}},
			},
			"created_at": schema.StringAttribute{Computed: true, MarkdownDescription: "When it was made (RFC 3339).", PlanModifiers: keep},
		},
	}
}

func (r *mailingSequenceResource) Configure(_ context.Context, req resource.ConfigureRequest, resp *resource.ConfigureResponse) {
	r.client = clientFrom(req.ProviderData, &resp.Diagnostics)
}

func (r *mailingSequenceResource) Create(ctx context.Context, req resource.CreateRequest, resp *resource.CreateResponse) {
	var plan mailingSequenceModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.CreateSequence(ctx, client.CreateSequence{
		ListID:         plan.ListID.ValueString(),
		Name:           plan.Name.ValueString(),
		Trigger:        plan.Trigger.ValueString(),
		Enabled:        client.Ptr(plan.Enabled.ValueBool()),
		Tracking:       client.Ptr(plan.Tracking.ValueBool()),
		GoalID:         stringPtr(plan.GoalID),
		GoalWindowDays: client.Ptr(plan.GoalWindowDays.ValueInt64()),
		Steps:          plan.steps(ctx, nil, &resp.Diagnostics),
	})
	if err != nil {
		apiError(&resp.Diagnostics, "create the sequence", err)
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *mailingSequenceResource) Read(ctx context.Context, req resource.ReadRequest, resp *resource.ReadResponse) {
	var state mailingSequenceModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.GetSequence(ctx, state.ID.ValueString())
	if client.IsNotFound(err) {
		resp.State.RemoveResource(ctx)
		return
	}
	if err != nil {
		apiError(&resp.Diagnostics, "read the sequence", err)
		return
	}
	state.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &state)...)
}

func (r *mailingSequenceResource) Update(ctx context.Context, req resource.UpdateRequest, resp *resource.UpdateResponse) {
	var plan, state mailingSequenceModel
	resp.Diagnostics.Append(req.Plan.Get(ctx, &plan)...)
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	live, err := r.client.GetSequence(ctx, plan.ID.ValueString())
	if err != nil {
		apiError(&resp.Diagnostics, "read the sequence's steps", err)
		return
	}
	steps := plan.steps(ctx, live.Steps, &resp.Diagnostics)
	if resp.Diagnostics.HasError() {
		return
	}
	s, err := r.client.UpdateSequence(ctx, plan.ID.ValueString(), client.UpdateSequence{
		Name:           client.Ptr(plan.Name.ValueString()),
		Trigger:        client.Ptr(plan.Trigger.ValueString()),
		Enabled:        client.Ptr(plan.Enabled.ValueBool()),
		Tracking:       client.Ptr(plan.Tracking.ValueBool()),
		GoalID:         clearable(plan.GoalID, state.GoalID),
		GoalWindowDays: client.Ptr(plan.GoalWindowDays.ValueInt64()),
		Steps:          &steps,
	})
	if err != nil {
		apiError(&resp.Diagnostics, "update the sequence", err)
		return
	}
	plan.fill(ctx, s, &resp.Diagnostics)
	resp.Diagnostics.Append(resp.State.Set(ctx, &plan)...)
}

func (r *mailingSequenceResource) Delete(ctx context.Context, req resource.DeleteRequest, resp *resource.DeleteResponse) {
	var state mailingSequenceModel
	resp.Diagnostics.Append(req.State.Get(ctx, &state)...)
	if resp.Diagnostics.HasError() {
		return
	}
	if err := r.client.DeleteSequence(ctx, state.ID.ValueString()); err != nil && !client.IsNotFound(err) {
		apiError(&resp.Diagnostics, "delete the sequence", err)
	}
}

func (r *mailingSequenceResource) ImportState(ctx context.Context, req resource.ImportStateRequest, resp *resource.ImportStateResponse) {
	resource.ImportStatePassthroughID(ctx, path.Root("id"), req, resp)
}
