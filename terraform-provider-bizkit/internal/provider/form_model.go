package provider

import (
	"context"

	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

type formModel struct {
	ID           types.String `tfsdk:"id"`
	WorkspaceID  types.String `tfsdk:"workspace_id"`
	ProjectID    types.String `tfsdk:"project_id"`
	Name         types.String `tfsdk:"name"`
	Enabled      types.Bool   `tfsdk:"enabled"`
	Fields       types.List   `tfsdk:"fields"`
	BotCheck     types.String `tfsdk:"bot_check"`
	MinFillMs    types.Int64  `tfsdk:"min_fill_ms"`
	RedirectURL  types.String `tfsdk:"redirect_url"`
	PublicKey    types.String `tfsdk:"public_key"`
	Endpoint     types.String `tfsdk:"endpoint"`
	ChallengeURL types.String `tfsdk:"challenge_url"`
	CreatedAt    types.String `tfsdk:"created_at"`
}

type fieldModel struct {
	Name      types.String `tfsdk:"name"`
	Kind      types.String `tfsdk:"kind"`
	Label     types.String `tfsdk:"label"`
	Required  types.Bool   `tfsdk:"required"`
	MaxLength types.Int64  `tfsdk:"max_length"`
	Options   types.List   `tfsdk:"options"`
	Multiple  types.Bool   `tfsdk:"multiple"`
}

var fieldObjectType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"name":       types.StringType,
	"kind":       types.StringType,
	"label":      types.StringType,
	"required":   types.BoolType,
	"max_length": types.Int64Type,
	"options":    types.ListType{ElemType: types.StringType},
	"multiple":   types.BoolType,
}}

// fill copies what the API returned into the model. It leaves the
// identity attributes (workspace, project) alone.
func (m *formModel) fill(ctx context.Context, f *client.Form, diags *diag.Diagnostics) {
	m.ID = types.StringValue(f.ID)
	m.Name = types.StringValue(f.Name)
	m.Enabled = types.BoolValue(f.Enabled)
	m.Fields = fieldsFromAPI(ctx, f.Fields, diags)
	m.BotCheck = types.StringValue(f.BotCheck)
	m.MinFillMs = types.Int64Value(f.MinFillMs)
	m.RedirectURL = types.StringPointerValue(f.RedirectURL)
	m.PublicKey = types.StringValue(f.PublicKey)
	m.Endpoint = types.StringValue(f.Endpoint)
	m.ChallengeURL = types.StringValue(f.ChallengeURL)
	m.CreatedAt = types.StringValue(f.CreatedAt)
}

func fieldsFromAPI(ctx context.Context, defs []client.FieldDef, diags *diag.Diagnostics) types.List {
	fields := make([]fieldModel, 0, len(defs))
	for _, def := range defs {
		options := def.Options
		if options == nil {
			options = []string{}
		}
		opts, d := types.ListValueFrom(ctx, types.StringType, options)
		diags.Append(d...)
		fields = append(fields, fieldModel{
			Name:      types.StringValue(def.Name),
			Kind:      types.StringValue(def.Kind),
			Label:     types.StringPointerValue(def.Label),
			Required:  types.BoolValue(def.Required),
			MaxLength: types.Int64PointerValue(def.MaxLength),
			Options:   opts,
			Multiple:  types.BoolValue(def.Multiple),
		})
	}
	list, d := types.ListValueFrom(ctx, fieldObjectType, fields)
	diags.Append(d...)
	return list
}

func fieldDefs(ctx context.Context, list types.List, diags *diag.Diagnostics) []client.FieldDef {
	out := []client.FieldDef{}
	if list.IsNull() || list.IsUnknown() {
		return out
	}
	var fields []fieldModel
	diags.Append(list.ElementsAs(ctx, &fields, false)...)
	for _, f := range fields {
		options := []string{}
		if !f.Options.IsNull() && !f.Options.IsUnknown() {
			diags.Append(f.Options.ElementsAs(ctx, &options, false)...)
		}
		out = append(out, client.FieldDef{
			Name:      f.Name.ValueString(),
			Kind:      f.Kind.ValueString(),
			Label:     stringPtr(f.Label),
			Required:  f.Required.ValueBool(),
			MaxLength: int64Ptr(f.MaxLength),
			Options:   options,
			Multiple:  f.Multiple.ValueBool(),
		})
	}
	return out
}
