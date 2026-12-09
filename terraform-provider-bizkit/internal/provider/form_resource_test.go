package provider

import (
	"fmt"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func formConfig(name, extra string) string {
	return fmt.Sprintf(`
resource "bizkit_form" "test" {
  project_id = %s
  name       = %q
  %s
}
`, sharedProject(), name, extra)
}

func formID(s *terraform.State) string {
	return s.RootModule().Resources["bizkit_form.test"].Primary.ID
}

func TestAccForm(t *testing.T) {
	name := "Contact " + uniq()
	c, workspace, project := accClient(t)
	var id string
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			if _, err := c.GetForm(bg, workspace, project, id); !client.IsNotFound(err) {
				return fmt.Errorf("form %s should be gone (err %v)", id, err)
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: formConfig(name, ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					func(s *terraform.State) error { id = formID(s); return nil },
					resource.TestCheckResourceAttr("bizkit_form.test", "enabled", "true"),
					resource.TestCheckResourceAttr("bizkit_form.test", "bot_check", "honeypot"),
					resource.TestCheckResourceAttr("bizkit_form.test", "min_fill_ms", "2000"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.#", "0"),
					resource.TestCheckNoResourceAttr("bizkit_form.test", "redirect_url"),
					resource.TestCheckResourceAttrSet("bizkit_form.test", "endpoint"),
					resource.TestCheckResourceAttrSet("bizkit_form.test", "public_key"),
					resource.TestCheckResourceAttrSet("bizkit_form.test", "challenge_url"),
				),
			},
			{
				Config: formConfig(name+" two", `
  enabled      = false
  bot_check    = "challenge"
  min_fill_ms  = 3500
  redirect_url = "https://example.com/thanks"
  fields = [
    { name = "email", kind = "email", required = true },
    { name = "note", kind = "text", label = "Note", max_length = 200 },
    { name = "plan", kind = "choice", options = ["free", "pro"], multiple = true },
  ]`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_form.test", "name", name+" two"),
					resource.TestCheckResourceAttr("bizkit_form.test", "enabled", "false"),
					resource.TestCheckResourceAttr("bizkit_form.test", "bot_check", "challenge"),
					resource.TestCheckResourceAttr("bizkit_form.test", "min_fill_ms", "3500"),
					resource.TestCheckResourceAttr("bizkit_form.test", "redirect_url", "https://example.com/thanks"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.#", "3"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.0.required", "true"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.1.max_length", "200"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.1.label", "Note"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.2.options.1", "pro"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.2.multiple", "true"),
				),
			},
			{ResourceName: "bizkit_form.test", ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importByProject("bizkit_form.test")},
			{
				// Import with the workspace in the ID too.
				ResourceName: "bizkit_form.test", ImportState: true, ImportStateVerify: true,
				ImportStateIdFunc: func(s *terraform.State) (string, error) {
					return workspace + "/" + project + "/" + formID(s), nil
				},
			},
			{
				// Dropping redirect_url and the fields clears them on the server.
				Config: formConfig(name+" two", `enabled = false`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr("bizkit_form.test", "redirect_url"),
					resource.TestCheckResourceAttr("bizkit_form.test", "fields.#", "0"),
					resource.TestCheckResourceAttr("bizkit_form.test", "bot_check", "honeypot"),
					resource.TestCheckResourceAttr("bizkit_form.test", "min_fill_ms", "2000"),
				),
			},
			{
				// A change made through the API shows in the plan.
				PreConfig: func() {
					if _, err := c.UpdateForm(bg, workspace, project, id, client.UpdateForm{Name: client.Ptr("Renamed behind Terraform")}); err != nil {
						t.Fatal(err)
					}
				},
				Config:             formConfig(name+" two", `enabled = false`),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: formConfig(name+" two", `enabled = false`),
				Check:  resource.TestCheckResourceAttr("bizkit_form.test", "name", name+" two"),
			},
		},
	})
}

func TestAccFormGoneFromTheServerIsRecreated(t *testing.T) {
	name := "Gone " + uniq()
	c, workspace, project := accClient(t)
	var id string
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: formConfig(name, ""),
				Check:  func(s *terraform.State) error { id = formID(s); return nil },
			},
			{
				PreConfig: func() {
					if err := c.DeleteForm(bg, workspace, project, id); err != nil {
						t.Fatal(err)
					}
				},
				Config:             formConfig(name, ""),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: formConfig(name, ""),
				Check: func(s *terraform.State) error {
					if formID(s) == id {
						return fmt.Errorf("the form should have a new ID")
					}
					return nil
				},
			},
		},
	})
}
