package provider

import (
	"fmt"
	"regexp"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
)

func scriptConfig(slug, script string) string {
	return fmt.Sprintf(`
resource "bizkit_project" "test" {
  slug = %q
  name = "Extensions"
}

resource "bizkit_form" "a" {
  project_id = bizkit_project.test.id
  name       = "Contact"
}

resource "bizkit_form" "b" {
  project_id = bizkit_project.test.id
  name       = "Signup"
}

resource "bizkit_extension_script" "test" {
  project_id = bizkit_project.test.id
  hook       = "forms.submission_created"
  %s
}
`, slug, script)
}

func TestAccExtensionScript(t *testing.T) {
	slug := "tfacc-" + uniq()
	const script = "bizkit_extension_script.test"
	source := `export default async function (input, ctx) { ctx.log("got " + input.submission.id); }`
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: scriptConfig(slug, fmt.Sprintf(`
  name   = "Log"
  source = %q`, source)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(script, "enabled", "true"),
					resource.TestCheckResourceAttr(script, "sync", "false"),
					resource.TestCheckResourceAttr(script, "available", "true"),
					resource.TestCheckResourceAttr(script, "target_ids.#", "0"),
					// The server adds one case on the point's sample input.
					resource.TestMatchResourceAttr(script, "tests", regexp.MustCompile(`^\[\{.*"name"`)),
				),
			},
			{
				Config: scriptConfig(slug, fmt.Sprintf(`
  name       = "Log signups"
  source     = %q
  enabled    = false
  target_ids = [bizkit_form.a.id, bizkit_form.b.id]
  tests = jsonencode([
    { name = "empty", input = { submission = { id = "s1" } }, expect = null },
    { name = "second", input = { submission = { id = "s2", data = {} } } },
  ])`, source)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(script, "name", "Log signups"),
					resource.TestCheckResourceAttr(script, "enabled", "false"),
					resource.TestCheckResourceAttr(script, "target_ids.#", "2"),
					resource.TestCheckTypeSetElemAttrPair(script, "target_ids.*", "bizkit_form.b", "id"),
				),
			},
			// Import reads the server's form of tests, which drops expect = null.
			{ResourceName: script, ImportState: true, ImportStateVerify: true, ImportStateVerifyIgnore: []string{"tests"}},
			{
				Config: scriptConfig(slug, fmt.Sprintf(`
  name   = "Log signups"
  source = %q
  tests  = jsonencode([])`, source)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(script, "enabled", "true"),
					resource.TestCheckResourceAttr(script, "target_ids.#", "0"),
					resource.TestCheckResourceAttr(script, "tests", "[]"),
				),
			},
		},
	})
}

func secretConfig(slug, value string) string {
	return fmt.Sprintf(`
resource "bizkit_project" "test" {
  slug = %q
  name = "Secrets"
}

resource "bizkit_extension_secret" "test" {
  project_id = bizkit_project.test.id
  name       = "SLACK_TOKEN"
  value      = %q
}
`, slug, value)
}

func TestAccExtensionSecret(t *testing.T) {
	slug := "tfacc-" + uniq()
	const secret = "bizkit_extension_secret.test"
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: secretConfig(slug, "first"),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(secret, "name", "SLACK_TOKEN"),
					resource.TestCheckResourceAttr(secret, "value", "first"),
					resource.TestCheckResourceAttrSet(secret, "updated_at"),
				),
			},
			{
				Config: secretConfig(slug, "second"),
				Check:  resource.TestCheckResourceAttr(secret, "value", "second"),
			},
			{ResourceName: secret, ImportState: true, ImportStateVerify: true, ImportStateVerifyIgnore: []string{"value"}},
		},
	})
}
