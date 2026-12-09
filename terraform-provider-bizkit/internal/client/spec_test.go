package client

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"reflect"
	"sort"
	"strings"
	"testing"
)

// The repo's openapi.json is the contract. These tests load it and check
// every call the client makes and every field it sends or reads against it,
// so a server change that drops or retypes a field fails here.

type spec struct {
	Paths      map[string]map[string]specOp `json:"paths"`
	Components struct {
		Schemas map[string]specSchema `json:"schemas"`
	} `json:"components"`
}

type specOp struct {
	OperationID string `json:"operationId"`
	RequestBody *struct {
		Content map[string]struct {
			Schema specSchema `json:"schema"`
		} `json:"content"`
	} `json:"requestBody"`
}

type specSchema struct {
	Ref        string                `json:"$ref"`
	Type       json.RawMessage       `json:"type"`
	Properties map[string]specSchema `json:"properties"`
	Required   []string              `json:"required"`
	Items      *specSchema           `json:"items"`
	OneOf      []specSchema          `json:"oneOf"`
	AllOf      []specSchema          `json:"allOf"`
}

func parseSpec(t *testing.T, raw []byte) spec {
	t.Helper()
	var s spec
	if err := json.Unmarshal(raw, &s); err != nil {
		t.Fatalf("parsing openapi.json: %v", err)
	}
	return s
}

func readSpec(t *testing.T) []byte {
	t.Helper()
	raw, err := os.ReadFile("../../../openapi.json")
	if err != nil {
		t.Fatalf("reading openapi.json: %v", err)
	}
	return raw
}

// shape is a schema with its refs, allOf and oneOf folded into one view.
type shape struct {
	types    map[string]bool
	props    map[string]specSchema
	items    *specSchema
	required []string
	// open means the schema puts no limit on the value.
	open bool
}

func (s spec) shape(schema specSchema) shape {
	out := shape{types: map[string]bool{}, props: map[string]specSchema{}}
	s.fold(schema, &out, true)
	if len(out.types) == 0 && len(out.props) == 0 && out.items == nil {
		out.open = true
	}
	return out
}

func (s spec) fold(schema specSchema, out *shape, top bool) {
	if schema.Ref != "" {
		s.fold(s.Components.Schemas[strings.TrimPrefix(schema.Ref, "#/components/schemas/")], out, top)
		return
	}
	if len(schema.Type) > 0 {
		var one string
		var many []string
		switch {
		case json.Unmarshal(schema.Type, &one) == nil:
			out.types[one] = true
		case json.Unmarshal(schema.Type, &many) == nil:
			for _, ty := range many {
				out.types[ty] = true
			}
		}
	}
	for name, prop := range schema.Properties {
		out.props[name] = prop
	}
	if schema.Items != nil {
		out.items = schema.Items
	}
	composite := len(schema.OneOf) > 0 || len(schema.AllOf) > 0
	if top && !composite {
		out.required = schema.Required
	}
	for _, part := range schema.OneOf {
		s.fold(part, out, false)
	}
	for _, part := range schema.AllOf {
		s.fold(part, out, false)
	}
}

var (
	rawMessageType = reflect.TypeOf(json.RawMessage{})
	intKinds       = map[reflect.Kind]bool{
		reflect.Int: true, reflect.Int8: true, reflect.Int16: true, reflect.Int32: true, reflect.Int64: true,
		reflect.Uint: true, reflect.Uint8: true, reflect.Uint16: true, reflect.Uint32: true, reflect.Uint64: true,
	}
)

func jsonName(f reflect.StructField) string {
	name, _, _ := strings.Cut(f.Tag.Get("json"), ",")
	return name
}

// checkType compares a Go type with a schema: its JSON type and, for
// objects and arrays, everything inside.
func (s spec) checkType(typ reflect.Type, schema specSchema, where string) []string {
	for typ.Kind() == reflect.Pointer {
		typ = typ.Elem()
	}
	if typ == rawMessageType || typ.Kind() == reflect.Interface {
		return nil
	}
	// Nullable[T] sends T, or null.
	if strings.HasPrefix(typ.Name(), "Nullable[") {
		value, _ := typ.FieldByName("Value")
		return s.checkType(value.Type, schema, where)
	}
	sh := s.shape(schema)
	has := func(names ...string) bool {
		if sh.open {
			return true
		}
		for _, n := range names {
			if sh.types[n] {
				return true
			}
		}
		return false
	}
	switch {
	case typ.Kind() == reflect.String:
		if !has("string") {
			return []string{fmt.Sprintf("%s: Go string, spec %v", where, keys(sh.types))}
		}
	case typ.Kind() == reflect.Bool:
		if !has("boolean") {
			return []string{fmt.Sprintf("%s: Go bool, spec %v", where, keys(sh.types))}
		}
	case intKinds[typ.Kind()]:
		if !has("integer", "number") {
			return []string{fmt.Sprintf("%s: Go integer, spec %v", where, keys(sh.types))}
		}
	case typ.Kind() == reflect.Slice:
		if !has("array") {
			return []string{fmt.Sprintf("%s: Go slice, spec %v", where, keys(sh.types))}
		}
		if sh.items != nil {
			return s.checkType(typ.Elem(), *sh.items, where+"[]")
		}
	case typ.Kind() == reflect.Map:
		if !has("object") {
			return []string{fmt.Sprintf("%s: Go map, spec %v", where, keys(sh.types))}
		}
	case typ.Kind() == reflect.Struct:
		if !has("object") {
			return []string{fmt.Sprintf("%s: Go struct, spec %v", where, keys(sh.types))}
		}
		return s.checkStruct(typ, schema, where, false)
	default:
		return []string{fmt.Sprintf("%s: unhandled Go type %s", where, typ)}
	}
	return nil
}

// checkStruct checks every JSON field of a Go struct against the schema's
// properties. A request struct must also carry every required property.
func (s spec) checkStruct(typ reflect.Type, schema specSchema, where string, request bool) []string {
	sh := s.shape(schema)
	if len(sh.props) == 0 {
		return []string{where + ": the schema has no properties"}
	}
	var errs []string
	have := map[string]bool{}
	for i := range typ.NumField() {
		field := typ.Field(i)
		name := jsonName(field)
		if name == "" || name == "-" {
			continue
		}
		have[name] = true
		prop, ok := sh.props[name]
		if !ok {
			errs = append(errs, fmt.Sprintf("%s.%s is not in the spec", where, name))
			continue
		}
		errs = append(errs, s.checkType(field.Type, prop, where+"."+name)...)
	}
	if request {
		for _, name := range sh.required {
			if !have[name] {
				errs = append(errs, fmt.Sprintf("%s lacks the spec's required %q", where, name))
			}
		}
	}
	return errs
}

func keys(set map[string]bool) []string {
	var out []string
	for k := range set {
		out = append(out, k)
	}
	sort.Strings(out)
	return out
}

func (s spec) body(path, method string) specSchema {
	op := s.Paths[path][method]
	if op.RequestBody == nil {
		return specSchema{}
	}
	return op.RequestBody.Content["application/json"].Schema
}

func ref(name string) specSchema { return specSchema{Ref: "#/components/schemas/" + name} }

const (
	ws       = "/api/v1/workspaces/{workspace_id}"
	projects = ws + "/projects"
	project  = projects + "/{project_id}"
)

// shapes is every struct the client sends or reads, with its schema.
func (s spec) shapes() []struct {
	name    string
	typ     any
	schema  specSchema
	request bool
} {
	type entry = struct {
		name    string
		typ     any
		schema  specSchema
		request bool
	}
	return []entry{
		{"Workspace", Workspace{}, ref("Workspace"), false},
		{"Project", Project{}, ref("Project"), false},
		{"projectList", projectList{}, ref("ProjectList"), false},
		{"CreateProject", CreateProject{}, s.body(projects, "post"), true},
		{"UpdateProject", UpdateProject{}, s.body(project, "patch"), true},
		{"FieldDef", FieldDef{}, ref("FieldDef"), true},
		{"Form", Form{}, ref("Form"), false},
		{"CreateForm", CreateForm{}, s.body(project+"/forms", "post"), true},
		{"UpdateForm", UpdateForm{}, s.body(project+"/forms/{form_id}", "patch"), true},
		{"EventIDSource", EventIDSource{}, ref("EventIdSource"), false},
		{"PresetInput", PresetInput{}, ref("PresetInput"), true},
		{"Feed", Feed{}, ref("Feed"), false},
		{"CreateFeed", CreateFeed{}, s.body(project+"/feeds", "post"), true},
		{"UpdateFeed", UpdateFeed{}, s.body(project+"/feeds/{feed_id}", "patch"), true},
		{"Script", Script{}, ref("Script"), false},
		{"CreateScript", CreateScript{}, s.body(project+"/scripts", "post"), true},
		{"UpdateScript", UpdateScript{}, s.body(project+"/scripts/{script_id}", "patch"), true},
		{"Expect", Expect{}, ref("Expect"), true},
		{"FetchReply", FetchReply{}, ref("FetchReply"), true},
		{"TestCase", TestCase{}, ref("TestCase"), true},
		{"TestCaseList", TestCaseList{}, ref("TestCaseList"), false},
		{"PutTestCases", PutTestCases{}, s.body(project+"/scripts/{script_id}/tests", "put"), true},
		{"SecretInfo", SecretInfo{}, ref("SecretInfo"), false},
		{"secretList", secretList{}, ref("SecretList"), false},
		{"PutSecret", PutSecret{}, s.body(project+"/secrets/{name}", "put"), true},
	}
}

// problems lists everything in the client that the spec does not back.
func problems(t *testing.T, raw []byte) []string {
	t.Helper()
	s := parseSpec(t, raw)
	var out []string
	for _, e := range s.shapes() {
		out = append(out, s.checkStruct(reflect.TypeOf(e.typ), e.schema, e.name, e.request)...)
	}
	out = append(out, s.operationProblems(t)...)
	return out
}

type call struct{ method, path string }

// recordCalls runs every client method against a server that answers 200
// with {} and returns the method and path of each request.
func recordCalls(t *testing.T) []call {
	t.Helper()
	var calls []call
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		calls = append(calls, call{r.Method, r.URL.Path})
		_, _ = w.Write([]byte("{}"))
	}))
	defer srv.Close()
	c, err := New(srv.URL, "bk_test", "WS", nil)
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	// Answers are {}, so a lookup that reads a list reports "not found";
	// only the request matters here.
	_, _ = c.GetWorkspace(ctx, "WS")
	_, _ = c.CreateProject(ctx, "WS", CreateProject{})
	_, _ = c.GetProject(ctx, "WS", "P")
	_, _ = c.ListProjects(ctx, "WS")
	_, _ = c.UpdateProject(ctx, "WS", "P", UpdateProject{})
	_ = c.DeleteProject(ctx, "WS", "P")
	_, _ = c.CreateForm(ctx, "WS", "P", CreateForm{})
	_, _ = c.GetForm(ctx, "WS", "P", "ID")
	_, _ = c.UpdateForm(ctx, "WS", "P", "ID", UpdateForm{})
	_ = c.DeleteForm(ctx, "WS", "P", "ID")
	_, _ = c.CreateFeed(ctx, "WS", "P", CreateFeed{})
	_, _ = c.GetFeed(ctx, "WS", "P", "ID")
	_, _ = c.UpdateFeed(ctx, "WS", "P", "ID", UpdateFeed{})
	_ = c.DeleteFeed(ctx, "WS", "P", "ID")
	_, _ = c.CreateScript(ctx, "WS", "P", CreateScript{})
	_, _ = c.GetScript(ctx, "WS", "P", "ID")
	_, _ = c.UpdateScript(ctx, "WS", "P", "ID", UpdateScript{})
	_ = c.DeleteScript(ctx, "WS", "P", "ID")
	_, _ = c.ListTestCases(ctx, "WS", "P", "ID")
	_, _ = c.PutTestCases(ctx, "WS", "P", "ID", nil)
	_, _ = c.PutSecret(ctx, "WS", "P", "NAME", "v")
	_, _ = c.GetSecret(ctx, "WS", "P", "NAME")
	_ = c.DeleteSecret(ctx, "WS", "P", "NAME")
	return calls
}

// resourceOps is each resource's operations, as the provider calls them.
var resourceOps = map[string][]struct{ id, method, path string }{
	"bizkit_workspace": {
		{"workspaces.get", "get", ws},
	},
	"bizkit_project": {
		{"projects.create", "post", projects},
		{"projects.get", "get", project},
		{"projects.list", "get", projects},
		{"projects.update", "patch", project},
		{"projects.delete", "delete", project},
	},
	"bizkit_secret": {
		{"secrets.put", "put", project + "/secrets/{name}"},
		{"secrets.list", "get", project + "/secrets"},
		{"secrets.delete", "delete", project + "/secrets/{name}"},
	},
	"bizkit_form": {
		{"forms.create", "post", project + "/forms"},
		{"forms.get", "get", project + "/forms/{form_id}"},
		{"forms.update", "patch", project + "/forms/{form_id}"},
		{"forms.delete", "delete", project + "/forms/{form_id}"},
	},
	"bizkit_feed": {
		{"feeds.create", "post", project + "/feeds"},
		{"feeds.get", "get", project + "/feeds/{feed_id}"},
		{"feeds.update", "patch", project + "/feeds/{feed_id}"},
		{"feeds.delete", "delete", project + "/feeds/{feed_id}"},
	},
	"bizkit_script": {
		{"scripts.create", "post", project + "/scripts"},
		{"scripts.get", "get", project + "/scripts/{script_id}"},
		{"scripts.update", "patch", project + "/scripts/{script_id}"},
		{"scripts.delete", "delete", project + "/scripts/{script_id}"},
		{"scripts.tests.list", "get", project + "/scripts/{script_id}/tests"},
		{"scripts.tests.put", "put", project + "/scripts/{script_id}/tests"},
	},
}

// matches reports whether a request path fits a spec path template.
func matches(template, path string) bool {
	want, got := strings.Split(template, "/"), strings.Split(path, "/")
	if len(want) != len(got) {
		return false
	}
	for i := range want {
		if !strings.HasPrefix(want[i], "{") && want[i] != got[i] {
			return false
		}
	}
	return true
}

// operationProblems checks that each resource's operations are in the spec
// with the expected method and path, and that the client calls each one.
func (s spec) operationProblems(t *testing.T) []string {
	t.Helper()
	var out []string
	calls := recordCalls(t)
	for resource, ops := range resourceOps {
		for _, op := range ops {
			got := s.Paths[op.path][op.method].OperationID
			if got != op.id {
				out = append(out, fmt.Sprintf("%s: %s %s is %q in the spec, want %q", resource, strings.ToUpper(op.method), op.path, got, op.id))
				continue
			}
			called := false
			for _, c := range calls {
				if strings.EqualFold(c.method, op.method) && matches(op.path, c.path) {
					called = true
				}
			}
			if !called {
				out = append(out, fmt.Sprintf("%s: the client never calls %s", resource, op.id))
			}
		}
	}
	// A call outside the table must still be a spec operation.
	for _, c := range calls {
		found := false
		for path, ops := range s.Paths {
			if _, ok := ops[strings.ToLower(c.method)]; ok && matches(path, c.path) {
				found = true
			}
		}
		if !found {
			out = append(out, fmt.Sprintf("%s %s is not an operation in openapi.json", c.method, c.path))
		}
	}
	return out
}

func TestClientMatchesTheSpec(t *testing.T) {
	if errs := problems(t, readSpec(t)); len(errs) > 0 {
		t.Fatalf("the client and openapi.json disagree:\n  %s", strings.Join(errs, "\n  "))
	}
}

// edit changes one schema's JSON in a copy of the spec.
func edit(t *testing.T, raw []byte, schema string, change func(schema map[string]any)) []byte {
	t.Helper()
	var doc map[string]any
	if err := json.Unmarshal(raw, &doc); err != nil {
		t.Fatal(err)
	}
	schemas := doc["components"].(map[string]any)["schemas"].(map[string]any)
	target, ok := schemas[schema].(map[string]any)
	if !ok {
		t.Fatalf("no schema %s", schema)
	}
	change(target)
	out, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	return out
}

func TestSpecChecksFailWhenTheSpecDropsOrRetypesAField(t *testing.T) {
	raw := readSpec(t)
	cases := map[string]struct {
		schema string
		change func(map[string]any)
		want   string
	}{
		"a response field is dropped": {"Feed", func(m map[string]any) {
			delete(m["properties"].(map[string]any), "retention_days")
		}, "Feed.retention_days is not in the spec"},
		"a response field is retyped": {"Form", func(m map[string]any) {
			m["properties"].(map[string]any)["min_fill_ms"] = map[string]any{"type": "string"}
		}, "Form.min_fill_ms: Go integer"},
		"a nested field is dropped": {"FieldDef", func(m map[string]any) {
			delete(m["properties"].(map[string]any), "max_length")
		}, "FieldDef.max_length is not in the spec"},
		"a response schema is dropped": {"Script", func(m map[string]any) {
			m["properties"] = map[string]any{}
		}, "the schema has no properties"},
		"a request field is dropped": {"PresetInput", func(m map[string]any) {
			delete(m["properties"].(map[string]any), "secrets")
		}, "PresetInput.secrets is not in the spec"},
		"a required request field is added": {"PresetInput", func(m map[string]any) {
			m["properties"].(map[string]any)["extra"] = map[string]any{"type": "string"}
			m["required"] = append(m["required"].([]any), "extra")
		}, `PresetInput lacks the spec's required "extra"`},
	}
	for name, tc := range cases {
		t.Run(name, func(t *testing.T) {
			errs := problems(t, edit(t, raw, tc.schema, tc.change))
			if !strings.Contains(strings.Join(errs, "\n"), tc.want) {
				t.Errorf("want a problem containing %q, got %v", tc.want, errs)
			}
		})
	}
}

func TestSpecChecksFailWhenAnOperationMoves(t *testing.T) {
	var doc map[string]any
	if err := json.Unmarshal(readSpec(t), &doc); err != nil {
		t.Fatal(err)
	}
	paths := doc["paths"].(map[string]any)
	delete(paths[project+"/feeds/{feed_id}"].(map[string]any), "patch")
	raw, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	errs := problems(t, raw)
	if !strings.Contains(strings.Join(errs, "\n"), "bizkit_feed") {
		t.Errorf("want a bizkit_feed problem, got %v", errs)
	}
}
