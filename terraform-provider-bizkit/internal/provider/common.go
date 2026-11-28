package provider

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/types"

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

// clearable turns a planned optional string into a PATCH value: set when
// it changed, null when it was removed, left out when unchanged.
func clearable(plan, state types.String) client.Nullable[string] {
	if plan.Equal(state) {
		return client.Nullable[string]{}
	}
	if plan.IsNull() {
		return client.Null[string]()
	}
	return client.Value(plan.ValueString())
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

// canonicalJSON re-encodes a JSON document with sorted keys, numbers as
// float64, and null values and empty arrays dropped from objects. The
// server leaves out empty insight query fields and writes numbers as
// floats (`0.0`), so two queries with the same canonical form mean the
// same thing.
func canonicalJSON(raw string) (string, error) {
	var v any
	if err := json.Unmarshal([]byte(raw), &v); err != nil {
		return "", err
	}
	out, err := json.Marshal(dropEmpty(v))
	return string(out), err
}

func dropEmpty(v any) any {
	switch t := v.(type) {
	case map[string]any:
		for k, child := range t {
			if arr, ok := child.([]any); child == nil || (ok && len(arr) == 0) {
				delete(t, k)
				continue
			}
			t[k] = dropEmpty(child)
		}
	case []any:
		for i := range t {
			t[i] = dropEmpty(t[i])
		}
	}
	return v
}

// sameJSON keeps the written form of a JSON attribute when the server's
// form means the same, so a plan never shows a diff the server caused.
func sameJSON(written types.String, server []byte, diags *diag.Diagnostics) types.String {
	got, err := canonicalJSON(string(server))
	if err != nil {
		diags.AddError("Unreadable JSON from the API", err.Error())
		return written
	}
	if !written.IsNull() && !written.IsUnknown() {
		if want, err := canonicalJSON(written.ValueString()); err == nil && want == got {
			return written
		}
	}
	return types.StringValue(got)
}

// sameTests keeps the written test cases when the server's mean the same.
// The server trims case names and leaves out a null expect; nothing else
// may differ, because an expect of [] or {} is an assertion and an input
// field set to null is not the same input as one left out.
func sameTests(written types.String, server []byte, diags *diag.Diagnostics) types.String {
	got, err := canonicalTests(string(server))
	if err != nil {
		diags.AddError("Unreadable test cases from the API", err.Error())
		return written
	}
	if !written.IsNull() && !written.IsUnknown() {
		if want, err := canonicalTests(written.ValueString()); err == nil && want == got {
			return written
		}
	}
	return types.StringValue(got)
}

func canonicalTests(raw string) (string, error) {
	var cases []map[string]any
	if err := json.Unmarshal([]byte(raw), &cases); err != nil {
		return "", err
	}
	if cases == nil {
		cases = []map[string]any{}
	}
	for _, c := range cases {
		if v, ok := c["expect"]; ok && v == nil {
			delete(c, "expect")
		}
		if name, ok := c["name"].(string); ok {
			c["name"] = strings.TrimSpace(name)
		}
	}
	out, err := json.Marshal(cases)
	return string(out), err
}
