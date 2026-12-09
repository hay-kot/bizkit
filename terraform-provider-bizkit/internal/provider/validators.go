package provider

import (
	"context"
	"encoding/json"
	"net/url"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
)

// trimmed rejects text with surrounding whitespace, which the API trims
// and so would read back differently from the config.
func trimmed() validator.String { return trimmedValidator{} }

type trimmedValidator struct{}

func (trimmedValidator) Description(context.Context) string {
	return "no leading or trailing whitespace"
}

func (v trimmedValidator) MarkdownDescription(ctx context.Context) string { return v.Description(ctx) }

func (trimmedValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	if s := req.ConfigValue.ValueString(); s != strings.TrimSpace(s) {
		resp.Diagnostics.AddAttributeError(req.Path, "Surrounding whitespace",
			"bizkit trims this value; remove the leading or trailing whitespace (a heredoc ends in a newline; use chomp()).")
	}
}

// canonicalURL rejects http(s) URLs that the API's URL parser would
// rewrite: an upper-case scheme or host, a default port, or a bare origin
// without its "/" path.
func canonicalURL() validator.String { return canonicalURLValidator{} }

type canonicalURLValidator struct{}

func (canonicalURLValidator) Description(context.Context) string {
	return "an http or https URL in the form bizkit stores it"
}

func (v canonicalURLValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (canonicalURLValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	raw := req.ConfigValue.ValueString()
	u, err := url.Parse(raw)
	if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
		resp.Diagnostics.AddAttributeError(req.Path, "Invalid URL", raw+" is not an http or https URL.")
		return
	}
	want := *u
	want.Host = strings.ToLower(u.Host)
	if (u.Scheme == "https" && u.Port() == "443") || (u.Scheme == "http" && u.Port() == "80") {
		want.Host = strings.ToLower(u.Hostname())
	}
	if want.Path == "" && want.RawPath == "" {
		want.Path = "/"
	}
	if canonical := want.String(); canonical != raw {
		resp.Diagnostics.AddAttributeError(req.Path, "URL isn't in canonical form",
			"bizkit stores "+raw+" as "+canonical+"; write it that way.")
	}
}

// jsonObject rejects text that isn't one JSON object.
func jsonObject() validator.String { return jsonObjectValidator{} }

type jsonObjectValidator struct{}

func (jsonObjectValidator) Description(context.Context) string { return "a JSON object" }

func (v jsonObjectValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (jsonObjectValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var obj map[string]any
	if err := json.Unmarshal([]byte(req.ConfigValue.ValueString()), &obj); err != nil || obj == nil {
		resp.Diagnostics.AddAttributeError(req.Path, "Not a JSON object",
			"Write the value as one JSON object, for example with jsonencode({...}).")
	}
}

// jsonValue rejects text that isn't one JSON value of any type.
func jsonValue() validator.String { return jsonValueValidator{} }

type jsonValueValidator struct{}

func (jsonValueValidator) Description(context.Context) string { return "a JSON value" }

func (v jsonValueValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (jsonValueValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	if !json.Valid([]byte(req.ConfigValue.ValueString())) {
		resp.Diagnostics.AddAttributeError(req.Path, "Not valid JSON",
			"Write the value as JSON, for example with jsonencode(...).")
	}
}
