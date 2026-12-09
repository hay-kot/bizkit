package provider

import (
	"context"
	"fmt"
	"reflect"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/planmodifier"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringplanmodifier"
	"github.com/hashicorp/terraform-plugin-framework/types"
	"github.com/hashicorp/terraform-plugin-framework/types/basetypes"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

// clientFrom takes the client Configure handed over. It is nil while the
// provider isn't configured yet (validation), which callers allow.
func clientFrom(data any, diags *diag.Diagnostics) *client.Client {
	if data == nil {
		return nil
	}
	c, ok := data.(*client.Client)
	if !ok {
		diags.AddError("Unexpected provider data", fmt.Sprintf("expected *client.Client, got %T", data))
		return nil
	}
	return c
}

func apiError(diags *diag.Diagnostics, action string, err error) {
	diags.AddError("Couldn't "+action, err.Error())
}

// stringPtr gives nil for a null or unknown string.
func stringPtr(v types.String) *string {
	if v.IsNull() || v.IsUnknown() {
		return nil
	}
	s := v.ValueString()
	return &s
}

// int64Ptr gives nil for a null or unknown number.
func int64Ptr(v types.Int64) *int64 {
	if v.IsNull() || v.IsUnknown() {
		return nil
	}
	n := v.ValueInt64()
	return &n
}

// nullableInt64 turns a planned optional number into a PATCH value: set,
// or null when the plan dropped it. A value the plan leaves unknown stays
// out of the request.
func nullableInt64(plan types.Int64) client.Nullable[int64] {
	switch {
	case plan.IsUnknown():
		return client.Nullable[int64]{}
	case plan.IsNull():
		return client.Null[int64]()
	default:
		return client.Value(plan.ValueInt64())
	}
}

func stringSet(ctx context.Context, v types.Set, diags *diag.Diagnostics) []string {
	out := []string{}
	if v.IsNull() || v.IsUnknown() {
		return out
	}
	diags.Append(v.ElementsAs(ctx, &out, false)...)
	return out
}

func setOf(ctx context.Context, values []string, diags *diag.Diagnostics) types.Set {
	if values == nil {
		values = []string{}
	}
	s, d := types.SetValueFrom(ctx, types.StringType, values)
	diags.Append(d...)
	return s
}

// workspaceIDAttribute is the `workspace_id` every resource has. It names
// the workspace the object lives in and falls back to the provider's.
func workspaceIDAttribute() schema.StringAttribute {
	return schema.StringAttribute{
		Optional: true, Computed: true,
		MarkdownDescription: "The workspace. Defaults to the provider's `workspace_id`. Changing it replaces the resource.",
		PlanModifiers: []planmodifier.String{
			stringplanmodifier.RequiresReplace(),
			stringplanmodifier.UseStateForUnknown(),
		},
	}
}

// resolveWorkspace picks the resource's workspace_id, or the provider's.
func resolveWorkspace(c *client.Client, configured types.String, diags *diag.Diagnostics) string {
	if id := configured.ValueString(); id != "" && !configured.IsUnknown() {
		return id
	}
	if c != nil && c.DefaultWorkspace() != "" {
		return c.DefaultWorkspace()
	}
	diags.AddAttributeError(path.Root("workspace_id"), "Missing workspace_id",
		"Set workspace_id on the resource, in the provider block, or in the BIZKIT_WORKSPACE_ID environment variable.")
	return ""
}

// importID reads an import ID of `want` segments, with the workspace as an
// optional leading one. The last want segments name the object; the
// workspace is "" when the ID leaves it out.
func importID(id string, want int) (workspace string, rest []string, err error) {
	parts := strings.Split(id, "/")
	switch len(parts) {
	case want:
	case want + 1:
		workspace, parts = parts[0], parts[1:]
	default:
		return "", nil, fmt.Errorf("got %q", id)
	}
	for _, p := range parts {
		if p == "" {
			return "", nil, fmt.Errorf("got %q", id)
		}
	}
	return workspace, parts, nil
}

// setImportAttrs writes the attributes an import ID carries; Read fills
// the rest. A missing workspace stays unknown for the provider default.
func setImportAttrs(ctx context.Context, c *client.Client, resp *resource.ImportStateResponse, workspace string, attrs map[string]string) {
	if workspace == "" && c != nil {
		workspace = c.DefaultWorkspace()
	}
	if workspace == "" {
		resp.Diagnostics.AddError("Missing workspace",
			"Import as <workspace_id>/..., or set workspace_id in the provider block or BIZKIT_WORKSPACE_ID.")
		return
	}
	resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root("workspace_id"), workspace)...)
	for name, value := range attrs {
		resp.Diagnostics.Append(resp.State.SetAttribute(ctx, path.Root(name), value)...)
	}
}

// jsonSubset reports whether every value in want is also in got. Objects
// in want may leave out keys that got has, such as defaults the server
// fills in, and null or empty values in want match a missing key. Lists
// match element by element.
func jsonSubset(want, got any) bool {
	switch w := want.(type) {
	case map[string]any:
		g, _ := got.(map[string]any)
		for key, wv := range w {
			gv, present := g[key]
			if !present {
				if isEmptyJSON(wv) {
					continue
				}
				return false
			}
			if !jsonSubset(wv, gv) {
				return false
			}
		}
		return true
	case []any:
		g, ok := got.([]any)
		if !ok || len(g) != len(w) {
			return false
		}
		for i := range w {
			if !jsonSubset(w[i], g[i]) {
				return false
			}
		}
		return true
	default:
		return reflect.DeepEqual(want, got)
	}
}

func isEmptyJSON(v any) bool {
	switch t := v.(type) {
	case nil:
		return true
	case []any:
		return len(t) == 0
	}
	return false
}

var basicObjectOptions = basetypes.ObjectAsOptions{}
