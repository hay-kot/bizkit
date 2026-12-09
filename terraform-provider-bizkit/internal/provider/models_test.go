package provider

import (
	"context"
	"encoding/json"
	"reflect"
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func noErrors(t *testing.T, diags diag.Diagnostics) {
	t.Helper()
	if diags.HasError() {
		t.Fatalf("diagnostics: %v", diags)
	}
}

func verifierObject(t *testing.T, v verifierModel) types.Object {
	t.Helper()
	obj, diags := types.ObjectValueFrom(context.Background(), verifierObjectType.AttrTypes, v)
	noErrors(t, diags)
	return obj
}

func presetVerifier(t *testing.T, preset string, secrets ...string) types.Object {
	t.Helper()
	var diags diag.Diagnostics
	set := setOf(context.Background(), secrets, &diags)
	noErrors(t, diags)
	return verifierObject(t, verifierModel{Preset: types.StringValue(preset), Secrets: set, Config: types.StringNull()})
}

func configVerifier(t *testing.T, config string) types.Object {
	t.Helper()
	return verifierObject(t, verifierModel{Preset: types.StringNull(), Secrets: types.SetNull(types.StringType), Config: types.StringValue(config)})
}

func readVerifier(t *testing.T, obj types.Object) verifierModel {
	t.Helper()
	var v verifierModel
	noErrors(t, obj.As(context.Background(), &v, basicObjectOptions))
	return v
}

func TestVerifierRequestSendsAPresetWithItsSecrets(t *testing.T) {
	var diags diag.Diagnostics
	raw := readVerifier(t, presetVerifier(t, "github", "GH_KEY")).request(context.Background(), &diags)
	noErrors(t, diags)
	if string(raw) != `{"preset":"github","secrets":["GH_KEY"]}` {
		t.Errorf("got %s", raw)
	}
}

func TestVerifierRequestSendsAFullConfigAsWritten(t *testing.T) {
	var diags diag.Diagnostics
	config := `{"kind":"hmac_body","header":"X-Sig","algorithm":"sha256","encoding":"hex","secrets":["K"]}`
	raw := readVerifier(t, configVerifier(t, config)).request(context.Background(), &diags)
	noErrors(t, diags)
	if string(raw) != config {
		t.Errorf("got %s", raw)
	}
}

func TestVerifierRequestRejectsBrokenConfigJSON(t *testing.T) {
	var diags diag.Diagnostics
	readVerifier(t, configVerifier(t, `{"kind":`)).request(context.Background(), &diags)
	if !diags.HasError() {
		t.Error("want an error")
	}
}

func TestVerifierValidate(t *testing.T) {
	set := types.SetValueMust(types.StringType, nil)
	cases := map[string]struct {
		in   verifierModel
		fail bool
	}{
		"preset and secrets": {verifierModel{Preset: types.StringValue("github"), Secrets: set, Config: types.StringNull()}, false},
		"config only":        {verifierModel{Preset: types.StringNull(), Secrets: types.SetNull(types.StringType), Config: types.StringValue(`{}`)}, false},
		"both forms":         {verifierModel{Preset: types.StringValue("github"), Secrets: set, Config: types.StringValue(`{}`)}, true},
		"neither":            {verifierModel{Preset: types.StringNull(), Secrets: types.SetNull(types.StringType), Config: types.StringNull()}, true},
		"preset alone":       {verifierModel{Preset: types.StringValue("github"), Secrets: types.SetNull(types.StringType), Config: types.StringNull()}, true},
		"secrets alone":      {verifierModel{Preset: types.StringNull(), Secrets: set, Config: types.StringNull()}, true},
		"config unknown":     {verifierModel{Preset: types.StringNull(), Secrets: types.SetNull(types.StringType), Config: types.StringUnknown()}, false},
	}
	for name, tc := range cases {
		if got := tc.in.validate() != ""; got != tc.fail {
			t.Errorf("%s: failed = %v, want %v", name, got, tc.fail)
		}
	}
}

const githubFromServer = `{"algorithm":"sha256","encoding":"hex","header":"X-Hub-Signature-256","kind":"hmac_body","prefix":"sha256=","preset":"github","secrets":["GH_KEY"]}`

func TestVerifierFromAPIReadsThePresetLabelAndSecretsBack(t *testing.T) {
	var diags diag.Diagnostics
	got := verifierFromAPI(context.Background(), presetVerifier(t, "github", "OLD"), json.RawMessage(githubFromServer), &diags)
	noErrors(t, diags)
	v := readVerifier(t, got)
	if v.Preset.ValueString() != "github" || !v.Config.IsNull() {
		t.Errorf("got %+v", v)
	}
	if names := stringSet(context.Background(), v.Secrets, &diags); !reflect.DeepEqual(names, []string{"GH_KEY"}) {
		t.Errorf("secrets = %v", names)
	}
}

func TestVerifierFromAPIReadsEd25519PublicKeysAsSecrets(t *testing.T) {
	var diags diag.Diagnostics
	server := `{"kind":"ed25519","preset":"discord","public_keys":["DISCORD_KEY"],"template":"{timestamp}{body}"}`
	got := verifierFromAPI(context.Background(), presetVerifier(t, "discord", "DISCORD_KEY"), json.RawMessage(server), &diags)
	noErrors(t, diags)
	if names := stringSet(context.Background(), readVerifier(t, got).Secrets, &diags); !reflect.DeepEqual(names, []string{"DISCORD_KEY"}) {
		t.Errorf("secrets = %v", names)
	}
}

func TestVerifierFromAPIKeepsTheWrittenConfigWhenTheServerOnlyAddsDefaults(t *testing.T) {
	var diags diag.Diagnostics
	written := `{"algorithm":"sha256","encoding":"hex","header":"x-sig","kind":"hmac_body","secrets":["K"]}`
	server := `{"algorithm":"sha256","encoding":"hex","header":"x-sig","kind":"hmac_body","prefix":"","secrets":["K"]}`
	got := verifierFromAPI(context.Background(), configVerifier(t, written), json.RawMessage(server), &diags)
	noErrors(t, diags)
	if v := readVerifier(t, got); v.Config.ValueString() != written || !v.Preset.IsNull() {
		t.Errorf("got %+v", v)
	}
}

func TestVerifierFromAPITakesTheServerConfigWhenItDiffers(t *testing.T) {
	var diags diag.Diagnostics
	written := `{"algorithm":"sha256","encoding":"hex","header":"x-sig","kind":"hmac_body","secrets":["K"]}`
	server := `{"algorithm":"sha512","encoding":"hex","header":"x-sig","kind":"hmac_body","prefix":"","secrets":["K"]}`
	got := verifierFromAPI(context.Background(), configVerifier(t, written), json.RawMessage(server), &diags)
	noErrors(t, diags)
	if v := readVerifier(t, got); v.Config.ValueString() != server {
		t.Errorf("got %s", v.Config.ValueString())
	}
}

func TestVerifierFromAPIPicksTheFormOnImport(t *testing.T) {
	var diags diag.Diagnostics
	null := types.ObjectNull(verifierObjectType.AttrTypes)
	preset := readVerifier(t, verifierFromAPI(context.Background(), null, json.RawMessage(githubFromServer), &diags))
	if preset.Preset.ValueString() != "github" || !preset.Config.IsNull() {
		t.Errorf("a labelled verifier should import as a preset: %+v", preset)
	}
	plain := readVerifier(t, verifierFromAPI(context.Background(), null, json.RawMessage(`{"kind":"none"}`), &diags))
	if !plain.Preset.IsNull() || plain.Config.ValueString() != `{"kind":"none"}` {
		t.Errorf("an unlabelled verifier should import as a config: %+v", plain)
	}
	noErrors(t, diags)
}

func TestEventIDRequest(t *testing.T) {
	ctx := context.Background()
	obj := func(header, pointer types.String) types.Object {
		o, diags := types.ObjectValueFrom(ctx, eventIDObjectType.AttrTypes, eventIDModel{Header: header, Pointer: pointer})
		noErrors(t, diags)
		return o
	}
	var diags diag.Diagnostics
	if _, set, _ := eventIDRequest(ctx, types.ObjectUnknown(eventIDObjectType.AttrTypes), &diags); set {
		t.Error("an unknown plan is left to the server")
	}
	if _, set, _ := eventIDRequest(ctx, types.ObjectNull(eventIDObjectType.AttrTypes), &diags); set {
		t.Error("a null plan is left to the server")
	}
	if src, set, clear := eventIDRequest(ctx, obj(types.StringNull(), types.StringNull()), &diags); !set || !clear || src != nil {
		t.Errorf("an empty object clears: %v %v %v", src, set, clear)
	}
	src, set, clear := eventIDRequest(ctx, obj(types.StringValue("X-Id"), types.StringNull()), &diags)
	if !set || clear || src == nil || *src.Header != "X-Id" || src.Pointer != nil {
		t.Errorf("a header sets: %+v %v %v", src, set, clear)
	}
	noErrors(t, diags)
}

func TestEventIDFromAPIKeepsTheEmptyObjectWhileTheServerHasNone(t *testing.T) {
	ctx := context.Background()
	var diags diag.Diagnostics
	empty, d := types.ObjectValueFrom(ctx, eventIDObjectType.AttrTypes, eventIDModel{Header: types.StringNull(), Pointer: types.StringNull()})
	noErrors(t, d)
	if got := eventIDFromAPI(ctx, empty, nil, &diags); !got.Equal(empty) {
		t.Errorf("empty object lost: %v", got)
	}
	if got := eventIDFromAPI(ctx, types.ObjectNull(eventIDObjectType.AttrTypes), nil, &diags); !got.IsNull() {
		t.Errorf("want null, got %v", got)
	}
	got := eventIDFromAPI(ctx, empty, &client.EventIDSource{Pointer: client.Ptr("/id")}, &diags)
	var m eventIDModel
	noErrors(t, got.As(ctx, &m, basicObjectOptions))
	if m.Pointer.ValueString() != "/id" || !m.Header.IsNull() {
		t.Errorf("got %+v", m)
	}
	noErrors(t, diags)
}

func TestFieldsRoundTripThroughTheModel(t *testing.T) {
	ctx := context.Background()
	var diags diag.Diagnostics
	defs := []client.FieldDef{
		{Name: "email", Kind: "email", Required: true, Options: []string{}},
		{Name: "plan", Kind: "choice", Label: client.Ptr("Plan"), Options: []string{"free", "pro"}, Multiple: true},
		{Name: "note", Kind: "text", MaxLength: client.Ptr(int64(50)), Options: nil},
	}
	list := fieldsFromAPI(ctx, defs, &diags)
	got := fieldDefs(ctx, list, &diags)
	noErrors(t, diags)
	defs[2].Options = []string{}
	if !reflect.DeepEqual(got, defs) {
		t.Errorf("got %+v, want %+v", got, defs)
	}
}

func TestFieldsFromAPIGivesAnEmptyListForNoFields(t *testing.T) {
	var diags diag.Diagnostics
	list := fieldsFromAPI(context.Background(), nil, &diags)
	noErrors(t, diags)
	if list.IsNull() || len(list.Elements()) != 0 {
		t.Errorf("got %v", list)
	}
}

func TestNullableInt64(t *testing.T) {
	if got := nullableInt64(types.Int64Null()); !got.Set || got.Value != nil {
		t.Errorf("a dropped value clears: %+v", got)
	}
	if got := nullableInt64(types.Int64Value(7)); !got.Set || *got.Value != 7 {
		t.Errorf("a value sets: %+v", got)
	}
	if got := nullableInt64(types.Int64Unknown()); got.Set {
		t.Errorf("an unknown value stays out: %+v", got)
	}
}

func TestFeedFillKeepsRetentionNull(t *testing.T) {
	var diags diag.Diagnostics
	m := feedModel{Verifier: presetVerifier(t, "github", "GH_KEY"), EventIDFrom: types.ObjectUnknown(eventIDObjectType.AttrTypes)}
	m.fill(context.Background(), &client.Feed{
		ID: "f", Name: "n", Enabled: true, IngestURL: "https://x/in/k", Verifier: json.RawMessage(githubFromServer),
		EventIDFrom: &client.EventIDSource{Header: client.Ptr("X-GitHub-Delivery")}, MaxBodyBytes: 1048576,
		RetentionDays: client.Ptr(int64(30)),
	}, &diags)
	noErrors(t, diags)
	if !m.RetentionCount.IsNull() || m.RetentionDays.ValueInt64() != 30 {
		t.Errorf("retention = %v, %v", m.RetentionDays, m.RetentionCount)
	}
	if m.EventIDFrom.IsNull() || m.MaxBodyBytes.ValueInt64() != 1048576 {
		t.Errorf("got %+v", m)
	}
}

func TestJSONSubset(t *testing.T) {
	parse := func(s string) any {
		var v any
		if err := json.Unmarshal([]byte(s), &v); err != nil {
			t.Fatal(err)
		}
		return v
	}
	cases := []struct {
		want, got string
		ok        bool
	}{
		{`{"a":1}`, `{"a":1,"b":2}`, true},
		{`{"a":1,"b":null}`, `{"a":1}`, true},
		{`{"a":1,"b":[]}`, `{"a":1}`, true},
		{`{"a":1,"b":"x"}`, `{"a":1}`, false},
		{`{"a":1}`, `{"a":2}`, false},
		{`{"a":[{"b":1}]}`, `{"a":[{"b":1,"c":2}]}`, true},
		{`{"a":["x","y"]}`, `{"a":["y","x"]}`, false},
		{`{"a":1.0}`, `{"a":1}`, true},
	}
	for _, tc := range cases {
		if got := jsonSubset(parse(tc.want), parse(tc.got)); got != tc.ok {
			t.Errorf("jsonSubset(%s, %s) = %v, want %v", tc.want, tc.got, got, tc.ok)
		}
	}
}

func TestImportID(t *testing.T) {
	ws, rest, err := importID("p1/f1", 2)
	if err != nil || ws != "" || !reflect.DeepEqual(rest, []string{"p1", "f1"}) {
		t.Errorf("two parts: %q %v %v", ws, rest, err)
	}
	ws, rest, err = importID("w1/p1/f1", 2)
	if err != nil || ws != "w1" || !reflect.DeepEqual(rest, []string{"p1", "f1"}) {
		t.Errorf("three parts: %q %v %v", ws, rest, err)
	}
	for _, bad := range []string{"", "p1", "a/b/c/d", "p1/", "/f1"} {
		if _, _, err := importID(bad, 2); err == nil {
			t.Errorf("%q should fail", bad)
		}
	}
}

func validate(v validator.String, value string) bool {
	resp := &validator.StringResponse{}
	v.ValidateString(context.Background(), validator.StringRequest{Path: path.Root("x"), ConfigValue: types.StringValue(value)}, resp)
	return !resp.Diagnostics.HasError()
}

func TestTrimmed(t *testing.T) {
	for value, ok := range map[string]bool{"Contact": true, "Two words": true, "Contact ": false, "\tx": false, "x\n": false} {
		if got := validate(trimmed(), value); got != ok {
			t.Errorf("trimmed(%q) = %v, want %v", value, got, ok)
		}
	}
}

func TestCanonicalURL(t *testing.T) {
	for value, ok := range map[string]bool{
		"https://example.com/":         true,
		"https://example.com/thanks":   true,
		"http://example.com:8080/hook": true,
		"https://example.com":          false,
		"https://EXAMPLE.com/":         false,
		"https://example.com:443/":     false,
		"ftp://example.com/":           false,
		"not a url":                    false,
	} {
		if got := validate(canonicalURL(), value); got != ok {
			t.Errorf("canonicalURL(%q) = %v, want %v", value, got, ok)
		}
	}
}

func TestJSONObject(t *testing.T) {
	for value, ok := range map[string]bool{`{}`: true, `{"kind":"none"}`: true, `[]`: false, `null`: false, `{`: false} {
		if got := validate(jsonObject(), value); got != ok {
			t.Errorf("jsonObject(%q) = %v, want %v", value, got, ok)
		}
	}
}
