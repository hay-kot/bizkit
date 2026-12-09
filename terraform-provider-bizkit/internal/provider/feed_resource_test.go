package provider

import (
	"fmt"
	"strings"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

func feedConfig(name, secret, body string) string {
	return fmt.Sprintf(`
resource "bizkit_secret" "key" {
  project_id = %[1]s
  name       = %[3]q
  value      = "whsec-test"
}

resource "bizkit_secret" "next" {
  project_id = %[1]s
  name       = "%[3]s_NEXT"
  value      = "whsec-next"
}

resource "bizkit_feed" "test" {
  project_id = %[1]s
  name       = %[2]q
  %[4]s
}
`, sharedProject(), name, secret, body)
}

func feedID(s *terraform.State) string {
	return s.RootModule().Resources["bizkit_feed.test"].Primary.ID
}

func TestAccFeedPreset(t *testing.T) {
	name := "GitHub " + uniq()
	secret := "TFACC_" + strings.ToUpper(uniq())
	c, workspace, project := accClient(t)
	var id string
	preset := func(extra string) string {
		return feedConfig(name, secret, fmt.Sprintf(`
  verifier = {
    preset  = "github"
    secrets = [bizkit_secret.key.name]
  }
  %s`, extra))
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			if _, err := c.GetFeed(bg, workspace, project, id); !client.IsNotFound(err) {
				return fmt.Errorf("feed %s should be gone (err %v)", id, err)
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: preset(""),
				Check: resource.ComposeAggregateTestCheckFunc(
					func(s *terraform.State) error { id = feedID(s); return nil },
					resource.TestCheckResourceAttr("bizkit_feed.test", "enabled", "true"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "verifier.preset", "github"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "verifier.secrets.#", "1"),
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "verifier.config"),
					// The preset sets the event ID source.
					resource.TestCheckResourceAttr("bizkit_feed.test", "event_id_from.header", "X-GitHub-Delivery"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "max_body_bytes", "1048576"),
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "retention_days"),
					resource.TestCheckResourceAttrSet("bizkit_feed.test", "ingest_url"),
				),
			},
			{
				Config: preset(`
  enabled         = false
  max_body_bytes  = 4096
  retention_days  = 7
  retention_count = 100
  event_id_from   = { pointer = "/id" }`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_feed.test", "enabled", "false"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "max_body_bytes", "4096"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "retention_days", "7"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "retention_count", "100"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "event_id_from.pointer", "/id"),
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "event_id_from.header"),
				),
			},
			{ResourceName: "bizkit_feed.test", ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importByProject("bizkit_feed.test")},
			{
				// Dropping retention clears it; the event ID source stays while the verifier does.
				Config: preset(`enabled = false`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "retention_days"),
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "retention_count"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "event_id_from.pointer", "/id"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "max_body_bytes", "4096"),
				),
			},
			{
				// An empty event_id_from stores every delivery, whatever the preset says.
				Config: preset(`
  enabled       = false
  event_id_from = {}`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "event_id_from.header"),
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "event_id_from.pointer"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "event_id_from.%", "2"),
				),
			},
			{
				// A new preset with two secrets: the server sets the new preset's event ID source.
				Config: feedConfig(name, secret, `
  verifier = {
    preset  = "stripe"
    secrets = [bizkit_secret.key.name, bizkit_secret.next.name]
  }`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_feed.test", "verifier.preset", "stripe"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "verifier.secrets.#", "2"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "enabled", "true"),
				),
			},
			{
				// A change made through the API shows in the plan.
				PreConfig: func() {
					if _, err := c.UpdateFeed(bg, workspace, project, id, client.UpdateFeed{Name: client.Ptr("Renamed behind Terraform")}); err != nil {
						t.Fatal(err)
					}
				},
				Config: feedConfig(name, secret, `
  verifier = {
    preset  = "stripe"
    secrets = [bizkit_secret.key.name, bizkit_secret.next.name]
  }`),
				PlanOnly:           true,
				ExpectNonEmptyPlan: true,
			},
			{
				Config: feedConfig(name, secret, `
  verifier = {
    preset  = "stripe"
    secrets = [bizkit_secret.key.name, bizkit_secret.next.name]
  }`),
				Check: resource.TestCheckResourceAttr("bizkit_feed.test", "name", name),
			},
		},
	})
}

func TestAccFeedFullConfig(t *testing.T) {
	name := "Custom " + uniq()
	secret := "TFACC_" + strings.ToUpper(uniq())
	config := func(algorithm string) string {
		return feedConfig(name, secret, fmt.Sprintf(`
  verifier = {
    config = jsonencode({
      kind      = "hmac_body"
      header    = "X-Signature"
      algorithm = %q
      encoding  = "hex"
      secrets   = [bizkit_secret.key.name]
    })
  }
  event_id_from = { header = "X-Delivery-Id" }`, algorithm))
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: config("sha256"),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr("bizkit_feed.test", "verifier.preset"),
					resource.TestCheckResourceAttrSet("bizkit_feed.test", "verifier.config"),
					resource.TestCheckResourceAttr("bizkit_feed.test", "event_id_from.header", "X-Delivery-Id"),
				),
			},
			{
				// The server adds defaults (an empty prefix); the plan stays empty.
				Config:   config("sha256"),
				PlanOnly: true,
			},
			{
				Config: config("sha512"),
				Check:  resource.TestMatchResourceAttr("bizkit_feed.test", "verifier.config", regexpContains(`"algorithm":"sha512"`)),
			},
			{
				// The imported config is the server's, with its defaults.
				ResourceName: "bizkit_feed.test", ImportState: true, ImportStateVerify: true, ImportStateIdFunc: importByProject("bizkit_feed.test"),
				ImportStateVerifyIgnore: []string{"verifier.config"},
			},
			{
				Config: feedConfig(name, secret, `verifier = { config = jsonencode({ kind = "none" }) }`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr("bizkit_feed.test", "verifier.config", `{"kind":"none"}`),
					resource.TestCheckResourceAttr("bizkit_feed.test", "enabled", "true"),
				),
			},
		},
	})
}

func TestAccFeedRejectsAVerifierInBothForms(t *testing.T) {
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: feedConfig("Both", "TFACC_BOTH", `
  verifier = {
    preset  = "github"
    secrets = ["TFACC_BOTH"]
    config  = jsonencode({ kind = "none" })
  }`),
				ExpectError: regexpContains(`Set either preset and secrets, or config`),
			},
			{
				Config:      feedConfig("Neither", "TFACC_NEITHER", `verifier = {}`),
				ExpectError: regexpContains(`Set preset and secrets, or config`),
			},
		},
	})
}
