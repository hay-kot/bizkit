package provider

import (
	"context"
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/attr"
	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func caseList(t *testing.T, models ...testCaseModel) types.List {
	t.Helper()
	list, diags := types.ListValueFrom(context.Background(), testCaseType, models)
	noErrors(t, diags)
	return list
}

func plainCase(name, input string) testCaseModel {
	return testCaseModel{
		Name:         types.StringValue(name),
		Input:        types.StringValue(input),
		ExpectOutput: types.StringNull(),
		LogsContain:  types.StringNull(),
		FetchReply:   types.ObjectNull(fetchReplyType.AttrTypes),
		Secrets:      types.MapNull(types.StringType),
	}
}

func TestTestCasesRequestExpectsAnyWithoutExpectOutput(t *testing.T) {
	var diags diag.Diagnostics
	got := testCasesRequest(context.Background(), caseList(t, plainCase("a", `{ "x" : 1 }`)), &diags)
	noErrors(t, diags)
	if len(got) != 1 || got[0].Expect.Kind != "any" || got[0].Expect.Output != nil {
		t.Fatalf("got %+v", got)
	}
	if string(got[0].Input) != `{"x":1}` {
		t.Errorf("input %s", got[0].Input)
	}
}

func TestTestCasesRequestSendsExpectOutputAsKindOutput(t *testing.T) {
	m := plainCase("a", `{}`)
	m.ExpectOutput = types.StringValue(`{"accept": true}`)
	m.LogsContain = types.StringValue("hello")
	m.Secrets = types.MapValueMust(types.StringType, map[string]attr.Value{"K": types.StringValue("v")})
	fr, d := types.ObjectValueFrom(context.Background(), fetchReplyType.AttrTypes, fetchReplyModel{Status: types.Int64Value(201), Body: types.StringValue("ok")})
	noErrors(t, d)
	m.FetchReply = fr
	var diags diag.Diagnostics
	got := testCasesRequest(context.Background(), caseList(t, m), &diags)
	noErrors(t, diags)
	c := got[0]
	if c.Expect.Kind != "output" || string(c.Expect.Output) != `{"accept":true}` {
		t.Errorf("expect %+v", c.Expect)
	}
	if *c.LogsContain != "hello" || c.Secrets["K"] != "v" || c.FetchReply.Status != 201 || c.FetchReply.Body != "ok" {
		t.Errorf("got %+v", c)
	}
}

func TestTestCasesFromAPIKeepsTheWrittenJSONWhenItMeansTheSame(t *testing.T) {
	prior := plainCase("a", `{ "b": 1, "a": 2 }`)
	prior.ExpectOutput = types.StringValue(`{"y":1,  "x":2}`)
	item := client.TestCase{
		Name:   "a",
		Input:  []byte(`{"a":2,"b":1}`),
		Expect: client.Expect{Kind: "output", Output: []byte(`{"x":2,"y":1}`)},
	}
	var diags diag.Diagnostics
	list := testCasesFromAPI(context.Background(), caseList(t, prior), []client.TestCase{item}, &diags)
	noErrors(t, diags)
	var got []testCaseModel
	noErrors(t, list.ElementsAs(context.Background(), &got, false))
	if got[0].Input.ValueString() != `{ "b": 1, "a": 2 }` || got[0].ExpectOutput.ValueString() != `{"y":1,  "x":2}` {
		t.Errorf("got %+v", got[0])
	}
}

func TestTestCasesFromAPINormalizesWithoutAPriorAndMapsAnyToNull(t *testing.T) {
	item := client.TestCase{Name: "a", Input: []byte(`{"b":1,"a":[1, 2]}`), Expect: client.Expect{Kind: "any"}}
	var diags diag.Diagnostics
	list := testCasesFromAPI(context.Background(), types.ListNull(testCaseType), []client.TestCase{item}, &diags)
	noErrors(t, diags)
	var got []testCaseModel
	noErrors(t, list.ElementsAs(context.Background(), &got, false))
	if got[0].Input.ValueString() != `{"a":[1,2],"b":1}` {
		t.Errorf("input %s", got[0].Input.ValueString())
	}
	if !got[0].ExpectOutput.IsNull() || !got[0].Secrets.IsNull() || !got[0].FetchReply.IsNull() {
		t.Errorf("got %+v", got[0])
	}
}

func TestTestCasesFromAPIChangedJSONShowsAsServerValue(t *testing.T) {
	prior := plainCase("a", `{"a":1}`)
	item := client.TestCase{Name: "a", Input: []byte(`{"a":2}`), Expect: client.Expect{Kind: "any"}}
	var diags diag.Diagnostics
	list := testCasesFromAPI(context.Background(), caseList(t, prior), []client.TestCase{item}, &diags)
	var got []testCaseModel
	noErrors(t, list.ElementsAs(context.Background(), &got, false))
	if got[0].Input.ValueString() != `{"a":2}` {
		t.Errorf("input %s", got[0].Input.ValueString())
	}
}

func TestTestCasesErrorPutsAFieldErrorOnItsAttribute(t *testing.T) {
	var diags diag.Diagnostics
	testCasesError(&diags, &client.APIError{Status: 422, Code: "validation", Message: "invalid", Fields: map[string][]string{
		"cases[1].expect": {"the hook point ignores the return value, so only `any` fits"},
	}})
	if len(diags) != 1 {
		t.Fatalf("got %v", diags)
	}
	want := path.Root("test_cases").AtListIndex(1).AtName("expect_output")
	withPath, ok := diags[0].(diag.DiagnosticWithPath)
	if !ok || !withPath.Path().Equal(want) {
		t.Errorf("got %v, want path %s", diags[0], want)
	}
}
