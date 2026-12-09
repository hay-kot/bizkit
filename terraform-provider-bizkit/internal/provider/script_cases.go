package provider

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"reflect"
	"regexp"
	"sort"
	"strconv"

	"github.com/hashicorp/terraform-plugin-framework-validators/int64validator"
	"github.com/hashicorp/terraform-plugin-framework-validators/listvalidator"
	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema"
	"github.com/hashicorp/terraform-plugin-framework/resource/schema/stringdefault"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

const testCasesAttribute = "test_cases"

type testCaseModel struct {
	Name         types.String `tfsdk:"name"`
	Input        types.String `tfsdk:"input"`
	ExpectOutput types.String `tfsdk:"expect_output"`
	LogsContain  types.String `tfsdk:"logs_contain"`
	FetchReply   types.Object `tfsdk:"fetch_reply"`
	Secrets      types.Map    `tfsdk:"secrets"`
}

type fetchReplyModel struct {
	Status types.Int64  `tfsdk:"status"`
	Body   types.String `tfsdk:"body"`
}

var fetchReplyType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"status": types.Int64Type,
	"body":   types.StringType,
}}

var testCaseType = types.ObjectType{AttrTypes: map[string]attr.Type{
	"name":          types.StringType,
	"input":         types.StringType,
	"expect_output": types.StringType,
	"logs_contain":  types.StringType,
	"fetch_reply":   fetchReplyType,
	"secrets":       types.MapType{ElemType: types.StringType},
}}

func testCasesAttributeSchema() schema.Attribute {
	return schema.ListNestedAttribute{
		Optional:   true,
		Validators: []validator.List{listvalidator.SizeAtMost(20)},
		MarkdownDescription: "The script's saved test cases, which the editor and the test run use. " +
			"Leave the attribute out and the provider does not manage the cases: it neither writes nor reads them, so cases saved in the UI or through the API stay as they are. " +
			"Set it, even to `[]`, and the provider owns the whole list: it saves exactly these cases, in this order, after each create and update, and reads them back on every refresh. " +
			"At most 20 cases and 256 KiB in total. An imported script has no `test_cases` in its state until the configuration sets them.",
		NestedObject: schema.NestedAttributeObject{Attributes: map[string]schema.Attribute{
			"name": schema.StringAttribute{
				Required: true, Validators: []validator.String{trimmed()},
				MarkdownDescription: "The case's name, 1 to 120 characters. It is unique in the script, ignoring case.",
			},
			"input": schema.StringAttribute{
				Required: true, Validators: []validator.String{jsonValue()},
				MarkdownDescription: "The script's first argument, as JSON, for example `jsonencode({ ... })`. Key order and white space don't matter.",
			},
			"expect_output": schema.StringAttribute{
				Optional: true, Validators: []validator.String{jsonValue()},
				MarkdownDescription: "The JSON value the script must return, for example `jsonencode({ accept = true })`. " +
					"Leave it out to only require that the run ends without an error. Only hook points that use the return value accept it.",
			},
			"logs_contain": schema.StringAttribute{
				Optional:            true,
				MarkdownDescription: "Text that at least one log line of the run must contain.",
			},
			"fetch_reply": schema.SingleNestedAttribute{
				Optional:            true,
				MarkdownDescription: "The answer every `ctx.fetch` call of the case gets. Nothing is sent. `200` with an empty body when left out.",
				Attributes: map[string]schema.Attribute{
					"status": schema.Int64Attribute{
						Required: true, Validators: []validator.Int64{int64validator.Between(100, 599)},
						MarkdownDescription: "The HTTP status, 100 to 599.",
					},
					"body": schema.StringAttribute{
						Optional: true, Computed: true, Default: stringdefault.StaticString(""),
						MarkdownDescription: "The response body, at most 64 KiB. Empty by default.",
					},
				},
			},
			"secrets": schema.MapAttribute{
				Optional: true, Sensitive: true, ElementType: types.StringType,
				MarkdownDescription: "Test values for `ctx.secrets`, by name, in place of the `<NAME>` placeholder. They are test data, not project secrets.",
			},
		}},
	}
}

// testCasesRequest turns the planned list into the API's cases. A case
// without expect_output expects kind "any".
func testCasesRequest(ctx context.Context, list types.List, diags *diag.Diagnostics) []client.TestCase {
	cases := []client.TestCase{}
	if list.IsNull() || list.IsUnknown() {
		return cases
	}
	var models []testCaseModel
	diags.Append(list.ElementsAs(ctx, &models, false)...)
	for i, m := range models {
		at := path.Root(testCasesAttribute).AtListIndex(i)
		c := client.TestCase{
			Name:        m.Name.ValueString(),
			Input:       compactJSON(m.Input.ValueString(), at.AtName("input"), diags),
			Expect:      client.Expect{Kind: "any"},
			LogsContain: stringPtr(m.LogsContain),
		}
		if !m.ExpectOutput.IsNull() && !m.ExpectOutput.IsUnknown() {
			c.Expect = client.Expect{Kind: "output", Output: compactJSON(m.ExpectOutput.ValueString(), at.AtName("expect_output"), diags)}
		}
		if !m.FetchReply.IsNull() && !m.FetchReply.IsUnknown() {
			var fr fetchReplyModel
			diags.Append(m.FetchReply.As(ctx, &fr, basicObjectOptions)...)
			c.FetchReply = &client.FetchReply{Status: fr.Status.ValueInt64(), Body: fr.Body.ValueString()}
		}
		if !m.Secrets.IsNull() && !m.Secrets.IsUnknown() {
			diags.Append(m.Secrets.ElementsAs(ctx, &c.Secrets, false)...)
		}
		cases = append(cases, c)
	}
	return cases
}

func compactJSON(text string, at path.Path, diags *diag.Diagnostics) json.RawMessage {
	var buf bytes.Buffer
	if err := json.Compact(&buf, []byte(text)); err != nil {
		diags.AddAttributeError(at, "Not valid JSON", err.Error())
		return json.RawMessage("null")
	}
	return buf.Bytes()
}

// testCasesFromAPI turns the API's cases into the attribute. prior is the
// planned or stored list: a JSON string that means the same as the
// server's keeps its written form, so key order and white space never
// show as a change.
func testCasesFromAPI(ctx context.Context, prior types.List, items []client.TestCase, diags *diag.Diagnostics) types.List {
	var before []testCaseModel
	if !prior.IsNull() && !prior.IsUnknown() {
		diags.Append(prior.ElementsAs(ctx, &before, false)...)
	}
	models := make([]testCaseModel, 0, len(items))
	for i, item := range items {
		var old testCaseModel
		if i < len(before) && before[i].Name.ValueString() == item.Name {
			old = before[i]
		}
		models = append(models, testCaseFromAPI(ctx, old, item, diags))
	}
	list, d := types.ListValueFrom(ctx, testCaseType, models)
	diags.Append(d...)
	return list
}

func testCaseFromAPI(ctx context.Context, old testCaseModel, item client.TestCase, diags *diag.Diagnostics) testCaseModel {
	m := testCaseModel{
		Name:         types.StringValue(item.Name),
		Input:        sameJSON(old.Input, item.Input),
		ExpectOutput: types.StringNull(),
		LogsContain:  types.StringNull(),
		FetchReply:   types.ObjectNull(fetchReplyType.AttrTypes),
		Secrets:      types.MapNull(types.StringType),
	}
	if item.Expect.Kind == "output" {
		m.ExpectOutput = sameJSON(old.ExpectOutput, item.Expect.Output)
	}
	if item.LogsContain != nil {
		m.LogsContain = types.StringValue(*item.LogsContain)
	}
	if item.FetchReply != nil {
		obj, d := types.ObjectValueFrom(ctx, fetchReplyType.AttrTypes, fetchReplyModel{
			Status: types.Int64Value(item.FetchReply.Status),
			Body:   types.StringValue(item.FetchReply.Body),
		})
		diags.Append(d...)
		m.FetchReply = obj
	}
	switch {
	case len(item.Secrets) > 0:
		secrets, d := types.MapValueFrom(ctx, types.StringType, item.Secrets)
		diags.Append(d...)
		m.Secrets = secrets
	case !old.Secrets.IsNull() && !old.Secrets.IsUnknown():
		m.Secrets = types.MapValueMust(types.StringType, map[string]attr.Value{})
	}
	return m
}

// sameJSON keeps the written text when it parses to the server's value,
// and otherwise uses the server's compact form, which has sorted keys.
func sameJSON(written types.String, server json.RawMessage) types.String {
	var got any
	if err := json.Unmarshal(server, &got); err != nil {
		return types.StringValue(string(server))
	}
	if !written.IsNull() && !written.IsUnknown() {
		var want any
		if json.Unmarshal([]byte(written.ValueString()), &want) == nil && reflect.DeepEqual(want, got) {
			return written
		}
	}
	out, err := json.Marshal(got)
	if err != nil {
		return types.StringValue(string(server))
	}
	return types.StringValue(string(out))
}

var caseFieldError = regexp.MustCompile(`^cases\[(\d+)\](?:\.(.+))?$`)

// testCasesError reports a failed save. A 422 names each problem field,
// such as `cases[1].expect`, and the diagnostic goes on that attribute.
func testCasesError(diags *diag.Diagnostics, err error) {
	var apiErr *client.APIError
	if !errors.As(err, &apiErr) || len(apiErr.Fields) == 0 {
		apiError(diags, "save the test cases", err)
		return
	}
	fields := make([]string, 0, len(apiErr.Fields))
	for f := range apiErr.Fields {
		fields = append(fields, f)
	}
	sort.Strings(fields)
	for _, f := range fields {
		at, detail := testCaseFieldPath(f), fmt.Sprintf("%s (%s)", joinProblems(apiErr.Fields[f]), f)
		diags.AddAttributeError(at, "Couldn't save the test cases", detail)
	}
}

func joinProblems(problems []string) string {
	out := ""
	for i, p := range problems {
		if i > 0 {
			out += "; "
		}
		out += p
	}
	return out
}

func testCaseFieldPath(field string) path.Path {
	root := path.Root(testCasesAttribute)
	m := caseFieldError.FindStringSubmatch(field)
	if m == nil {
		return root
	}
	index, _ := strconv.Atoi(m[1])
	at := root.AtListIndex(index)
	switch m[2] {
	case "":
		return at
	case "name":
		return at.AtName("name")
	case "expect":
		return at.AtName("expect_output")
	case "fetch_reply.status":
		return at.AtName("fetch_reply").AtName("status")
	case "fetch_reply", "fetch_reply.body":
		return at.AtName("fetch_reply")
	case "secrets":
		return at.AtName("secrets")
	}
	return at
}
