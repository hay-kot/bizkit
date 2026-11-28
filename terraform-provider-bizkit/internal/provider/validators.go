package provider

import (
	"context"
	"encoding/json"
	"net/url"
	"regexp"
	"strings"

	"github.com/hashicorp/terraform-plugin-framework/schema/validator"
	"github.com/hashicorp/terraform-plugin-framework/types"
)

// lowercaseElements rejects set elements with upper case or surrounding
// space, which the API would rewrite and so show as a diff on every plan.
func lowercaseElements() validator.Set { return lowercaseValidator{} }

type lowercaseValidator struct{}

func (lowercaseValidator) Description(context.Context) string {
	return "every value is lower case, with no surrounding space"
}

func (v lowercaseValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (lowercaseValidator) ValidateSet(ctx context.Context, req validator.SetRequest, resp *validator.SetResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var values []types.String
	resp.Diagnostics.Append(req.ConfigValue.ElementsAs(ctx, &values, false)...)
	for _, v := range values {
		if v.IsUnknown() || v.IsNull() {
			continue
		}
		s := v.ValueString()
		if s != strings.ToLower(strings.TrimSpace(s)) {
			resp.Diagnostics.AddAttributeError(req.Path, "Value isn't normalized",
				"bizkit stores "+s+" as "+strings.ToLower(strings.TrimSpace(s))+"; write it that way.")
		}
	}
}

// nonBlank matches text with at least one non-space character. The API
// stores blank text as null, so a blank value would never match its read.
var nonBlank = regexp.MustCompile(`\S`)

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

// storedPath rejects a page path ("/..." values only; event names pass)
// that bizkit would rewrite when it stores it: non-ASCII or characters a
// URL path escapes, "?" and "#" (which end a path), "\" (which a URL
// parser reads as "/"), or "." and ".." segments, which it resolves.
func storedPath() validator.String { return storedPathValidator{} }

type storedPathValidator struct{}

func (storedPathValidator) Description(context.Context) string {
	return "a page path in the form bizkit stores it"
}

func (v storedPathValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (storedPathValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	p := req.ConfigValue.ValueString()
	if !strings.HasPrefix(p, "/") {
		return
	}
	for _, segment := range strings.Split(p, "/") {
		if segment == "." || segment == ".." {
			resp.Diagnostics.AddAttributeError(req.Path, "Path has dot segments",
				"bizkit resolves . and .. in "+p+"; write the resolved path.")
			return
		}
	}
	for _, r := range p {
		if r <= ' ' || r > '~' || strings.ContainsRune("\"<>`{}?#\\", r) {
			resp.Diagnostics.AddAttributeError(req.Path, "Path isn't percent-encoded",
				"bizkit stores "+p+" percent-encoded, as a browser sends it (/über is /%C3%BCber); write it that way.")
			return
		}
	}
}

// hostnamePattern rejects hostnames the API refuses: it takes a hostname
// or "*." and a hostname, labels of letters, digits and inner hyphens.
func hostnamePattern() validator.Set { return hostnameValidator{} }

type hostnameValidator struct{}

var hostLabel = regexp.MustCompile(`^[A-Za-z0-9]([A-Za-z0-9-]{0,61}[A-Za-z0-9])?$`)

func (hostnameValidator) Description(context.Context) string {
	return "every value is a hostname, or *. and a hostname"
}

func (v hostnameValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (hostnameValidator) ValidateSet(ctx context.Context, req validator.SetRequest, resp *validator.SetResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var values []types.String
	resp.Diagnostics.Append(req.ConfigValue.ElementsAs(ctx, &values, false)...)
	for _, v := range values {
		if v.IsUnknown() || v.IsNull() {
			continue
		}
		if !isHostnamePattern(v.ValueString()) {
			resp.Diagnostics.AddAttributeError(req.Path, "Invalid hostname",
				v.ValueString()+" must be a hostname, or *. and a hostname.")
		}
	}
}

func isHostnamePattern(pattern string) bool {
	host := strings.TrimPrefix(pattern, "*.")
	if host == "" || len(host) > 253 {
		return false
	}
	for _, label := range strings.Split(host, ".") {
		if !hostLabel.MatchString(label) {
			return false
		}
	}
	return true
}

// jsonArray rejects text that isn't one JSON array.
func jsonArray() validator.String { return jsonArrayValidator{} }

type jsonArrayValidator struct{}

func (jsonArrayValidator) Description(context.Context) string { return "a JSON array" }

func (v jsonArrayValidator) MarkdownDescription(ctx context.Context) string {
	return v.Description(ctx)
}

func (jsonArrayValidator) ValidateString(_ context.Context, req validator.StringRequest, resp *validator.StringResponse) {
	if req.ConfigValue.IsNull() || req.ConfigValue.IsUnknown() {
		return
	}
	var arr []any
	if err := json.Unmarshal([]byte(req.ConfigValue.ValueString()), &arr); err != nil || arr == nil {
		resp.Diagnostics.AddAttributeError(req.Path, "Not a JSON array",
			"Write the value as one JSON array, for example with jsonencode([...]).")
	}
}
