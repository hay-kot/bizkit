package provider

import (
	"fmt"
	"regexp"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/plancheck"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func regexpContains(pattern string) *regexp.Regexp {
	return regexp.MustCompile(regexp.QuoteMeta(pattern))
}

func scriptConfig(hook, name, source, extra string) string {
	nameLine := ""
	if name != "" {
		nameLine = fmt.Sprintf("name = %q", name)
	}
	return fmt.Sprintf(`
resource "bizkit_form" "owner" {
  project_id = %[1]s
  name       = "Script owner"
}

resource "bizkit_feed" "owner" {
  project_id = %[1]s
  name       = "Script owner"
  verifier   = { config = jsonencode({ kind = "script" }) }
}

resource "bizkit_script" "test" {
  project_id  = %[1]s
  target_kind = "forms.form"
  target_id   = bizkit_form.owner.id
  hook        = %[2]q
  %[3]s
  source      = %[4]q
  %[5]s
}

resource "bizkit_script" "on_feed" {
  project_id  = %[1]s
  target_kind = "feeds.feed"
  target_id   = bizkit_feed.owner.id
  hook        = "feeds.verify"
  source      = "export default function (input, ctx) { return { accept: true }; }"
}
`, sharedProject(), hook, nameLine, source, extra)
}

const (
	scriptV1 = "export default function (input, ctx) { ctx.log('one'); }\n"
	scriptV2 = "export default function (input, ctx) { ctx.log('two'); }\n"
)

func TestAccScript(t *testing.T) {
	c, workspace, project := accClient(t)
	var id string
	scriptID := func(s *terraform.State) string {
		return s.RootModule().Resources["bizkit_script.test"].Primary.ID
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			if _, err := c.GetScript(bg, workspace, project, id); !client.IsNotFound(err) {
				return fmt.Errorf("script %s should be gone (err %v)", id, err)
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: scriptConfig("forms.submission_created", "", scriptV1, ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					func(s *terraform.State) error { id = scriptID(s); return nil },
					resource.TestCheckResourceAttr("bizkit_script.test", "target_kind", "forms.form"),
					resource.TestCheckResourceAttrPair("bizkit_script.test", "target_id", "bizkit_form.owner", "id"),
					resource.TestCheckResourceAttr("bizkit_script.test", "name", "forms.submission_created"),
					resource.TestCheckResourceAttr("bizkit_script.test", "enabled", "true"),
					resource.TestCheckResourceAttr("bizkit_script.test", "source", scriptV1),
					resource.TestCheckResourceAttr("bizkit_script.on_feed", "hook", "feeds.verify"),
				),
			},
			{
				Config: scriptConfig("forms.submission_created", "Notify", scriptV2, "enabled = false"),
				ConfigPlanChecks: resource.ConfigPlanChecks{PreApply: []plancheck.PlanCheck{
					plancheck.ExpectResourceAction("bizkit_script.test", plancheck.ResourceActionUpdate),
				}},
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_script.test", "name", "Notify"),
					resource.TestCheckResourceAttr("bizkit_script.test", "source", scriptV2),
					resource.TestCheckResourceAttr("bizkit_script.test", "enabled", "false"),
				),
			},
			{ResourceName: "bizkit_script.test", ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importByProject("bizkit_script.test")},
			{ResourceName: "bizkit_script.on_feed", ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importByProject("bizkit_script.on_feed")},
			{
				// A change made through the API shows in the plan.
				PreConfig: func() {
					if _, err := c.UpdateScript(bg, workspace, project, id, client.UpdateScript{Source: client.Ptr(scriptV1)}); err != nil {
						t.Fatal(err)
					}
				},
				Config:             scriptConfig("forms.submission_created", "Notify", scriptV2, "enabled = false"),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: scriptConfig("forms.submission_created", "Notify", scriptV2, "enabled = false"),
				Check:  resource.TestCheckResourceAttr("bizkit_script.test", "source", scriptV2),
			},
			{
				// The hook never changes in place, so a new hook replaces the script.
				Config: scriptConfig("forms.pre_validate", "Notify", scriptV2, "enabled = false"),
				ConfigPlanChecks: resource.ConfigPlanChecks{PreApply: []plancheck.PlanCheck{
					plancheck.ExpectResourceAction("bizkit_script.test", plancheck.ResourceActionReplace),
				}},
				Check: resource.TestCheckResourceAttr("bizkit_script.test", "hook", "forms.pre_validate"),
			},
		},
	})
}

const (
	casesTwo = `
  test_cases = [
    {
      name          = "accepts"
      input         = jsonencode({ form = { name = "contact" }, fields = { email = "a@example.com" } })
      expect_output = jsonencode({ accept = true })
      logs_contain  = "checked"
      secrets       = { TOKEN = "t-123" }
    },
    {
      name        = "rejects"
      input       = jsonencode({ fields = {} })
      fetch_reply = { status = 503 }
    },
  ]`
	casesChanged = `
  test_cases = [
    {
      name          = "accepts"
      input         = "{ \"fields\": {\"email\": \"a@example.com\"}, \"form\": {\"name\": \"contact\"} }"
      expect_output = jsonencode({ accept = true })
      logs_contain  = "checked"
      secrets       = { TOKEN = "t-123" }
    },
    {
      name          = "rejects"
      input         = jsonencode({ fields = {} })
      expect_output = jsonencode({ accept = false, reason = "empty" })
      fetch_reply   = { status = 200, body = "{}" }
    },
  ]`
	preValidate = "forms.pre_validate"
)

func TestAccScriptTestCases(t *testing.T) {
	c, workspace, project := accClient(t)
	var id string
	saved := func(s *terraform.State) ([]client.TestCase, error) {
		id = s.RootModule().Resources["bizkit_script.test"].Primary.ID
		return c.ListTestCases(bg, workspace, project, id)
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: scriptConfig(preValidate, "", scriptV1, casesTwo),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.#", "2"),
					resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.0.name", "accepts"),
					resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.1.name", "rejects"),
					resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.1.fetch_reply.status", "503"),
					resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.1.fetch_reply.body", ""),
					resource.TestCheckNoResourceAttr("bizkit_script.test", "test_cases.1.expect_output"),
					func(s *terraform.State) error {
						cases, err := saved(s)
						if err != nil {
							return err
						}
						if len(cases) != 2 || cases[0].Expect.Kind != "output" || cases[1].Expect.Kind != "any" || cases[0].Secrets["TOKEN"] != "t-123" {
							return fmt.Errorf("saved cases: %+v", cases)
						}
						return nil
					},
				),
			},
			{
				// A case changes in place; the same JSON in another key order is no diff.
				Config: scriptConfig(preValidate, "", scriptV1, casesChanged),
				ConfigPlanChecks: resource.ConfigPlanChecks{PreApply: []plancheck.PlanCheck{
					plancheck.ExpectResourceAction("bizkit_script.test", plancheck.ResourceActionUpdate),
				}},
				Check: func(s *terraform.State) error {
					cases, err := saved(s)
					if err != nil {
						return err
					}
					if len(cases) != 2 || cases[1].Expect.Kind != "output" || cases[1].FetchReply == nil || cases[1].FetchReply.Body != "{}" {
						return fmt.Errorf("saved cases: %+v", cases)
					}
					return nil
				},
			},
			{
				// A change made through the API shows in the plan.
				PreConfig: func() {
					if _, err := c.PutTestCases(bg, workspace, project, id, []client.TestCase{{Name: "other", Input: []byte(`1`), Expect: client.Expect{Kind: "any"}}}); err != nil {
						t.Fatal(err)
					}
				},
				Config:             scriptConfig(preValidate, "", scriptV1, casesChanged),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: scriptConfig(preValidate, "", scriptV1, casesChanged),
				Check:  resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.#", "2"),
			},
			{
				// An empty list owns the cases and clears them.
				Config: scriptConfig(preValidate, "", scriptV1, "test_cases = []"),
				Check: func(s *terraform.State) error {
					cases, err := saved(s)
					if err != nil || len(cases) != 0 {
						return fmt.Errorf("saved cases: %+v (err %v)", cases, err)
					}
					return nil
				},
			},
			{
				Config: scriptConfig(preValidate, "", scriptV1, casesTwo),
				Check:  resource.TestCheckResourceAttr("bizkit_script.test", "test_cases.#", "2"),
			},
			{
				// Without the attribute the provider stops managing the cases:
				// they stay on the server, the state drops them and there is no diff.
				Config: scriptConfig(preValidate, "", scriptV1, ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr("bizkit_script.test", "test_cases.#"),
					func(s *terraform.State) error {
						cases, err := saved(s)
						if err != nil || len(cases) != 2 {
							return fmt.Errorf("saved cases: %+v (err %v)", cases, err)
						}
						return nil
					},
				),
			},
			{
				Config:   scriptConfig(preValidate, "", scriptV1, ""),
				PlanOnly: true,
			},
		},
	})
}

func TestAccScriptTestCasesRejectedByTheAPI(t *testing.T) {
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{{
			// forms.submission_created ignores the return value, so only `any` fits.
			Config: scriptConfig("forms.submission_created", "", scriptV1, `
  test_cases = [{
    name          = "wants output"
    input         = jsonencode({})
    expect_output = jsonencode({ accept = true })
  }]`),
			ExpectError: regexp.MustCompile(`(?s)Couldn't save the test cases.*only .any. fits`),
		}},
	})
}
