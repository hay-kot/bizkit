package provider

import (
	"fmt"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"
)

// analyticsConfig is a project with an analytics site, plus extra.
func analyticsConfig(slug, site, extra string) string {
	return fmt.Sprintf(`
resource "bizkit_project" "test" {
  slug = %q
  name = "Analytics"
}

resource "bizkit_analytics_site" "test" {
  project_id = bizkit_project.test.id
  %s
}
%s
`, slug, site, extra)
}

func TestAccAnalyticsSite(t *testing.T) {
	slug := "tfacc-" + uniq()
	const site = "bizkit_analytics_site.test"
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: analyticsConfig(slug, "", ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttrPair(site, "id", "bizkit_project.test", "id"),
					resource.TestCheckResourceAttr(site, "identity_mode", "cookieless"),
					resource.TestCheckResourceAttr(site, "hostnames.#", "0"),
					resource.TestCheckResourceAttrSet(site, "key"),
					resource.TestCheckResourceAttrSet(site, "snippet"),
				),
			},
			{
				Config: analyticsConfig(slug, `
  identity_mode = "after_identify"
  hostnames     = ["www.example.com", "example.com", "*.example.org"]`, ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(site, "identity_mode", "after_identify"),
					resource.TestCheckResourceAttr(site, "hostnames.#", "3"),
					resource.TestCheckTypeSetElemAttr(site, "hostnames.*", "*.example.org"),
				),
			},
			{ResourceName: site, ImportState: true, ImportStateVerify: true},
			{
				Config: analyticsConfig(slug, "", ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(site, "identity_mode", "cookieless"),
					resource.TestCheckResourceAttr(site, "hostnames.#", "0"),
				),
			},
		},
	})
}

func goalConfig(name, kind, match string) string {
	return fmt.Sprintf(`
resource "bizkit_analytics_goal" "test" {
  project_id = bizkit_project.test.id
  name       = %q
  kind       = %q
  match      = %q
}
`, name, kind, match)
}

// importPair builds a <project_id>/<id> import ID from a resource's state.
func importPair(address string) resource.ImportStateIdFunc {
	return func(s *terraform.State) (string, error) {
		rs, ok := s.RootModule().Resources[address]
		if !ok {
			return "", fmt.Errorf("%s is not in state", address)
		}
		return rs.Primary.Attributes["project_id"] + "/" + rs.Primary.ID, nil
	}
}

func TestAccAnalyticsGoal(t *testing.T) {
	slug := "tfacc-" + uniq()
	const goal = "bizkit_analytics_goal.test"
	var firstID string
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: analyticsConfig(slug, "", goalConfig("Signup", "event", "signup_completed")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(goal, "kind", "event"),
					resource.TestCheckResourceAttr(goal, "match", "signup_completed"),
					func(s *terraform.State) error {
						firstID = s.RootModule().Resources[goal].Primary.ID
						return nil
					},
				),
			},
			{
				Config: analyticsConfig(slug, "", goalConfig("Pricing", "page", "/pricing")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(goal, "name", "Pricing"),
					resource.TestCheckResourceAttr(goal, "match", "/pricing"),
					func(s *terraform.State) error {
						if s.RootModule().Resources[goal].Primary.ID == firstID {
							return fmt.Errorf("a changed goal must be replaced")
						}
						return nil
					},
				),
			},
			{ResourceName: goal, ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importPair(goal)},
			{
				Config: analyticsConfig(slug, "", ""),
				Check: func(s *terraform.State) error {
					if _, ok := s.RootModule().Resources[goal]; ok {
						return fmt.Errorf("the goal is still in state")
					}
					return nil
				},
			},
		},
	})
}
