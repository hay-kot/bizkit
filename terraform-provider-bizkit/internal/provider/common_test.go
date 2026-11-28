package provider

import (
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/diag"
	"github.com/hashicorp/terraform-plugin-framework/types"
)

func TestSameJSONKeepsTheWrittenQueryWhenOnlyTheServerFormDiffers(t *testing.T) {
	written := types.StringValue(`{"measure":null,"kind":"people","filters":[{"key":"n","op":"gt","value":0}],"breakdown":null}`)
	server := []byte(`{"kind":"people","filters":[{"key":"n","op":"gt","value":0.0}]}`)
	var diags diag.Diagnostics
	if got := sameJSON(written, server, &diags); !got.Equal(written) || diags.HasError() {
		t.Fatalf("got %s, %v", got, diags)
	}
}

func TestSameJSONTakesTheServerQueryWhenItMeansSomethingElse(t *testing.T) {
	written := types.StringValue(`{"kind":"events","event":"a"}`)
	server := []byte(`{"kind":"events","event":"b","filters":[]}`)
	var diags diag.Diagnostics
	if got := sameJSON(written, server, &diags).ValueString(); got != `{"event":"b","kind":"events"}` {
		t.Fatalf("got %s", got)
	}
}

func TestSameJSONFillsAnImportedQuery(t *testing.T) {
	var diags diag.Diagnostics
	got := sameJSON(types.StringNull(), []byte(`{"kind":"events","event":"signup","measure":"users"}`), &diags)
	if got.ValueString() != `{"event":"signup","kind":"events","measure":"users"}` {
		t.Fatalf("got %s", got)
	}
}

func TestCanonicalTestsKeepsAssertions(t *testing.T) {
	a, _ := canonicalTests(`[{"name":" a ","input":{"p":null},"expect":null}]`)
	b, _ := canonicalTests(`[{"input":{"p":null},"name":"a"}]`)
	if a != b {
		t.Errorf("a null expect and a trimmed name must match: %s vs %s", a, b)
	}
	empty, _ := canonicalTests(`[{"name":"a","input":{},"expect":[]}]`)
	none, _ := canonicalTests(`[{"name":"a","input":{}}]`)
	if empty == none {
		t.Error("expect [] is an assertion and must not match a missing expect")
	}
	nullInput, _ := canonicalTests(`[{"name":"a","input":{"person":null}}]`)
	noInput, _ := canonicalTests(`[{"name":"a","input":{}}]`)
	if nullInput == noInput {
		t.Error("an input field set to null must not match one left out")
	}
}
