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
