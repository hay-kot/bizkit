package provider

import (
	"fmt"
	"strings"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func secretConfig(name, value string) string {
	return fmt.Sprintf(`
resource "bizkit_secret" "test" {
  project_id = %s
  name       = %q
  value      = %q
}
`, sharedProject(), name, value)
}

func secretExists(t *testing.T, name string) (bool, error) {
	t.Helper()
	c, workspace, project := accClient(t)
	_, err := c.GetSecret(bg, workspace, project, name)
	if client.IsNotFound(err) {
		return false, nil
	}
	return err == nil, err
}

func TestAccSecret(t *testing.T) {
	name := "TFACC_" + strings.ToUpper(uniq())
	c, workspace, project := accClient(t)
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			if ok, err := secretExists(t, name); err != nil || ok {
				return fmt.Errorf("secret %s should be gone (err %v)", name, err)
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: secretConfig(name, "first"),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_secret.test", "name", name),
					resource.TestCheckResourceAttr("bizkit_secret.test", "value", "first"),
					resource.TestCheckResourceAttr("bizkit_secret.test", "id", project+"/"+name),
					resource.TestCheckResourceAttrSet("bizkit_secret.test", "updated_at"),
					func(*terraform.State) error {
						if ok, err := secretExists(t, name); err != nil || !ok {
							return fmt.Errorf("secret %s should exist (err %v)", name, err)
						}
						return nil
					},
				),
			},
			{
				Config: secretConfig(name, "second"),
				Check:  resource.TestCheckResourceAttr("bizkit_secret.test", "value", "second"),
			},
			{
				// The API never returns a value, so an import has none.
				ResourceName: "bizkit_secret.test", ImportState: true, ImportStateVerify: true,
				ImportStateVerifyIgnore: []string{"value"},
			},
			{
				ResourceName: "bizkit_secret.test", ImportState: true,
				ImportStateId: workspace + "/" + project + "/" + name,
				ImportStateCheck: func(states []*terraform.InstanceState) error {
					if len(states) != 1 || states[0].Attributes["workspace_id"] != workspace {
						return fmt.Errorf("import with a workspace prefix gave %v", states)
					}
					return nil
				},
			},
			{
				PreConfig: func() {
					if err := c.DeleteSecret(bg, workspace, project, name); err != nil {
						t.Fatal(err)
					}
				},
				Config:             secretConfig(name, "second"),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: secretConfig(name, "second"),
				Check: func(*terraform.State) error {
					if ok, err := secretExists(t, name); err != nil || !ok {
						return fmt.Errorf("apply should put the secret again (err %v)", err)
					}
					return nil
				},
			},
		},
	})
}
