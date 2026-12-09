package provider

import (
	"fmt"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/plancheck"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func projectConfig(extra string) string {
	return fmt.Sprintf(`
resource "bizkit_project" "test" {
  %s
}

data "bizkit_project" "by_id" {
  id = bizkit_project.test.id
}

data "bizkit_workspace" "current" {}
`, extra)
}

// forget drops a project from the state without deleting it. An API token
// can't delete projects, so every test that creates one ends with it.
const forget = `
removed {
  from = bizkit_project.test
  lifecycle {
    destroy = false
  }
}
`

func TestAccProject(t *testing.T) {
	slug := "tfacc-" + uniq()
	renamed := slug + "-b"
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: projectConfig(fmt.Sprintf("name = \"Acceptance\"\n  slug = %q", slug)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_project.test", "slug", slug),
					resource.TestCheckResourceAttrSet("bizkit_project.test", "id"),
					resource.TestCheckResourceAttrSet("bizkit_project.test", "workspace_id"),
					resource.TestCheckResourceAttrSet("bizkit_project.test", "created_at"),
					resource.TestCheckResourceAttrPair("data.bizkit_project.by_id", "slug", "bizkit_project.test", "slug"),
					resource.TestCheckResourceAttrPair("data.bizkit_workspace.current", "id", "bizkit_project.test", "workspace_id"),
					resource.TestCheckResourceAttrSet("data.bizkit_workspace.current", "slug"),
				),
			},
			{
				Config: projectConfig(fmt.Sprintf("name = \"Acceptance renamed\"\n  slug = %q", renamed)),
				ConfigPlanChecks: resource.ConfigPlanChecks{PreApply: []plancheck.PlanCheck{
					plancheck.ExpectResourceAction("bizkit_project.test", plancheck.ResourceActionUpdate),
				}},
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_project.test", "name", "Acceptance renamed"),
					resource.TestCheckResourceAttr("bizkit_project.test", "slug", renamed),
				),
			},
			{ResourceName: "bizkit_project.test", ImportState: true, ImportStateVerify: true},
			{Config: forget},
		},
	})
}

func TestAccProjectSlugFromName(t *testing.T) {
	name := "Derived " + uniq()
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: projectConfig(fmt.Sprintf("name = %q", name)),
				Check:  resource.TestCheckResourceAttrSet("bizkit_project.test", "slug"),
			},
			{
				// The slug the server made stays when the name changes.
				Config: projectConfig(fmt.Sprintf("name = %q", name+" two")),
				Check:  resource.TestCheckResourceAttr("bizkit_project.test", "name", name+" two"),
			},
			{Config: forget},
		},
	})
}

func TestAccProjectDriftAndGone(t *testing.T) {
	slug := "tfacc-" + uniq()
	c, workspace, _ := accClient(t)
	var id string
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: projectConfig(fmt.Sprintf("name = \"Drift\"\n  slug = %q", slug)),
				Check: func(s *terraform.State) error {
					id = s.RootModule().Resources["bizkit_project.test"].Primary.ID
					return nil
				},
			},
			{
				PreConfig: func() {
					name := "Changed behind Terraform"
					if _, err := c.UpdateProject(bg, workspace, id, client.UpdateProject{Name: client.Ptr(name)}); err != nil {
						t.Fatal(err)
					}
				},
				Config:             projectConfig(fmt.Sprintf("name = \"Drift\"\n  slug = %q", slug)),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: projectConfig(fmt.Sprintf("name = \"Drift\"\n  slug = %q", slug)),
				Check:  resource.TestCheckResourceAttr("bizkit_project.test", "name", "Drift"),
			},
			{Config: forget},
		},
	})
}
