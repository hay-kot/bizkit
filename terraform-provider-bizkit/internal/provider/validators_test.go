package provider

import (
	"context"
	"testing"

	"github.com/hashicorp/terraform-plugin-framework/path"
	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"
)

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
		"https://Example.com/":         false,
		"https://example.com:443/x":    false,
		"ftp://example.com/":           false,
		"example.com/":                 false,
	} {
		if got := validate(canonicalURL(), value); got != ok {
			t.Errorf("canonicalURL(%q) = %v, want %v", value, got, ok)
		}
	}
}

func TestStoredPathAndHostnameRules(t *testing.T) {
	for p, ok := range map[string]bool{
		"/pricing": true, "/blog/*": true, "/%C3%BCber-uns": true, "signup_completed": true,
		"/über-uns": false, "/a/./b": false, "/a/../b": false, "/a b": false, "/a?b": false, `/a\\b`: false,
	} {
		if validate(storedPath(), p) != ok {
			t.Errorf("storedPath(%q) valid = %v, want %v", p, !ok, ok)
		}
	}
	for host, ok := range map[string]bool{
		"example.com": true, "*.example.com": true, "localhost": true, "a-b.example.co.uk": true,
		"": false, "*.": false, "bad..host": false, "-a.com": false, "example.com:8080": false,
	} {
		if isHostnamePattern(host) != ok {
			t.Errorf("isHostnamePattern(%q) = %v", host, !ok)
		}
	}
}

func TestJSONArray(t *testing.T) {
	for value, ok := range map[string]bool{`[]`: true, `[{"name":"a","input":{}}]`: true, `{}`: false, `null`: false, `[`: false, `"x"`: false} {
		if got := validate(jsonArray(), value); got != ok {
			t.Errorf("jsonArray(%q) = %v, want %v", value, got, ok)
		}
	}
}
