package provider

import (
	"context"
	"encoding/json"
	"fmt"

	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

type feedModel struct {
	ID             types.String `tfsdk:"id"`
	WorkspaceID    types.String `tfsdk:"workspace_id"`
	ProjectID      types.String `tfsdk:"project_id"`
	Name           types.String `tfsdk:"name"`
	Enabled        types.Bool   `tfsdk:"enabled"`
	Verifier       types.Object `tfsdk:"verifier"`
	EventIDFrom    types.Object `tfsdk:"event_id_from"`
	MaxBodyBytes   types.Int64  `tfsdk:"max_body_bytes"`
	RetentionDays  types.Int64  `tfsdk:"retention_days"`
	RetentionCount types.Int64  `tfsdk:"retention_count"`
	IngestURL      types.String `tfsdk:"ingest_url"`
	CreatedAt      types.String `tfsdk:"created_at"`
}

// verifierModel is the `verifier` attribute. A feed uses the preset form
// (Preset and Secrets) or the full form (Config), never both.
type verifierModel struct {
	Preset  types.String `tfsdk:"preset"`
	Secrets types.Set    `tfsdk:"secrets"`
	Config  types.String `tfsdk:"config"`
}

var verifierObjectType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"preset":  types.StringType,
	"secrets": types.SetType{ElemType: types.StringType},
	"config":  types.StringType,
}}

type eventIDModel struct {
	Header  types.String `tfsdk:"header"`
	Pointer types.String `tfsdk:"pointer"`
}

var eventIDObjectType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"header":  types.StringType,
	"pointer": types.StringType,
}}

// validate reports a verifier that mixes the two forms or is in neither.
// A value that is still unknown can't be judged yet.
func (v verifierModel) validate() string {
	if v.Preset.IsUnknown() || v.Secrets.IsUnknown() || v.Config.IsUnknown() {
		return ""
	}
	preset := !v.Preset.IsNull() || !v.Secrets.IsNull()
	full := !v.Config.IsNull()
	switch {
	case preset && full:
		return "Set either preset and secrets, or config, not both."
	case !preset && !full:
		return "Set preset and secrets, or config."
	case preset && (v.Preset.IsNull() || v.Secrets.IsNull()):
		return "A preset verifier needs both preset and secrets."
	}
	return ""
}

// request builds the API's VerifierInput: a preset with its secrets, or
// the full config as written.
func (v verifierModel) request(ctx context.Context, diags *diag.Diagnostics) json.RawMessage {
	if !v.Config.IsNull() {
		var compact json.RawMessage
		if err := json.Unmarshal([]byte(v.Config.ValueString()), &compact); err != nil {
			diags.AddError("Invalid verifier config", err.Error())
			return nil
		}
		return compact
	}
	raw, err := json.Marshal(client.PresetInput{Preset: v.Preset.ValueString(), Secrets: stringSet(ctx, v.Secrets, diags)})
	if err != nil {
		diags.AddError("Couldn't encode the verifier", err.Error())
	}
	return raw
}

// verifierFromAPI turns the server's expanded verifier into the attribute.
// prior is the planned or stored value, which says what form the config
// uses and what its text looks like; it is null for an import.
//
// The server stores a preset as a full config, with its label kept inside
// (`preset`). A preset-form verifier reads that label and the secret
// names back. A full-form verifier keeps the written text when it is a
// subset of the server's, because the server fills in defaults such as an
// empty `prefix`.
func verifierFromAPI(ctx context.Context, prior types.Object, raw json.RawMessage, diags *diag.Diagnostics) types.Object {
	var server map[string]any
	if err := json.Unmarshal(raw, &server); err != nil || server == nil {
		diags.AddError("Unreadable verifier from the API", fmt.Sprintf("%s: %v", raw, err))
		return types.ObjectNull(verifierObjectType.AttrTypes)
	}

	var before verifierModel
	if !prior.IsNull() && !prior.IsUnknown() {
		diags.Append(prior.As(ctx, &before, basicObjectOptions)...)
	}
	label, _ := server["preset"].(string)
	usePreset := before.Config.IsNull() || before.Config.IsUnknown()
	if prior.IsNull() || prior.IsUnknown() {
		usePreset = label != ""
	}

	out := verifierModel{
		Preset:  types.StringNull(),
		Secrets: types.SetNull(types.StringType),
		Config:  types.StringNull(),
	}
	if usePreset {
		out.Preset = types.StringValue(label)
		if label == "" {
			out.Preset = before.Preset
		}
		names, _ := server["secrets"].([]any)
		if keys, ok := server["public_keys"].([]any); ok {
			names = keys
		}
		list := make([]string, 0, len(names))
		for _, n := range names {
			if s, ok := n.(string); ok {
				list = append(list, s)
			}
		}
		out.Secrets = setOf(ctx, list, diags)
	} else {
		out.Config = canonicalConfig(before.Config, server, diags)
	}
	obj, d := types.ObjectValueFrom(ctx, verifierObjectType.AttrTypes, out)
	diags.Append(d...)
	return obj
}

func canonicalConfig(written types.String, server map[string]any, diags *diag.Diagnostics) types.String {
	if !written.IsNull() && !written.IsUnknown() {
		var want any
		if json.Unmarshal([]byte(written.ValueString()), &want) == nil && jsonSubset(want, server) {
			return written
		}
	}
	out, err := json.Marshal(server)
	if err != nil {
		diags.AddError("Couldn't encode the verifier", err.Error())
	}
	return types.StringValue(string(out))
}

// eventIDRequest reads the planned event_id_from. set is false when the
// plan leaves it to the server (unknown); clear is true when the plan is
// the empty object, which means "no event ID source".
func eventIDRequest(ctx context.Context, plan types.Object, diags *diag.Diagnostics) (source *client.EventIDSource, set, clear bool) {
	if plan.IsUnknown() || plan.IsNull() {
		return nil, false, false
	}
	var m eventIDModel
	diags.Append(plan.As(ctx, &m, basicObjectOptions)...)
	if m.Header.IsNull() && m.Pointer.IsNull() {
		return nil, true, true
	}
	return &client.EventIDSource{Header: stringPtr(m.Header), Pointer: stringPtr(m.Pointer)}, true, false
}

// eventIDFromAPI turns the server's source into the attribute. An empty
// object the user wrote to clear the source stays an empty object while
// the server has none.
func eventIDFromAPI(ctx context.Context, prior types.Object, source *client.EventIDSource, diags *diag.Diagnostics) types.Object {
	if source == nil {
		if !prior.IsNull() && !prior.IsUnknown() {
			var m eventIDModel
			diags.Append(prior.As(ctx, &m, basicObjectOptions)...)
			if m.Header.IsNull() && m.Pointer.IsNull() {
				return prior
			}
		}
		return types.ObjectNull(eventIDObjectType.AttrTypes)
	}
	obj, d := types.ObjectValueFrom(ctx, eventIDObjectType.AttrTypes, eventIDModel{
		Header:  types.StringPointerValue(source.Header),
		Pointer: types.StringPointerValue(source.Pointer),
	})
	diags.Append(d...)
	return obj
}

// fill copies what the API returned into the model, keeping the written
// form of the verifier and the empty event_id_from. It leaves the identity
// attributes (workspace, project) alone.
func (m *feedModel) fill(ctx context.Context, f *client.Feed, diags *diag.Diagnostics) {
	m.ID = types.StringValue(f.ID)
	m.Name = types.StringValue(f.Name)
	m.Enabled = types.BoolValue(f.Enabled)
	m.Verifier = verifierFromAPI(ctx, m.Verifier, f.Verifier, diags)
	m.EventIDFrom = eventIDFromAPI(ctx, m.EventIDFrom, f.EventIDFrom, diags)
	m.MaxBodyBytes = types.Int64Value(f.MaxBodyBytes)
	m.RetentionDays = types.Int64PointerValue(f.RetentionDays)
	m.RetentionCount = types.Int64PointerValue(f.RetentionCount)
	m.IngestURL = types.StringValue(f.IngestURL)
	m.CreatedAt = types.StringValue(f.CreatedAt)
}
