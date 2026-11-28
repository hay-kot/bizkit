package provider

import (
	"context"
	"fmt"
	"os"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"
)

func TestAccWorkspaceFeatures(t *testing.T) {
	const features = "bizkit_workspace_features.test"
	config := func(disabled string) string {
		return fmt.Sprintf(`resource "bizkit_workspace_features" "test" { disabled = %s }`, disabled)
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			got, err := testClient(t).GetFeatures(context.Background())
			if err != nil {
				return err
			}
			for _, f := range got {
				if !f.Enabled {
					return fmt.Errorf("destroy must turn %s on again", f.Name)
				}
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: config(`["webhooks", "analytics"]`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(features, "id", os.Getenv("BIZKIT_WORKSPACE_ID")),
					resource.TestCheckResourceAttr(features, "disabled.#", "2"),
					resource.TestCheckTypeSetElemAttr(features, "disabled.*", "analytics"),
				),
			},
			{
				Config: config(`["webhooks"]`),
				Check:  resource.TestCheckResourceAttr(features, "disabled.#", "1"),
			},
			{ResourceName: features, ImportState: true, ImportStateId: os.Getenv("BIZKIT_WORKSPACE_ID"), ImportStateVerify: true},
			{
				Config: config(`[]`),
				Check:  resource.TestCheckResourceAttr(features, "disabled.#", "0"),
			},
		},
	})
}

func TestAccMailSettings(t *testing.T) {
	const mail = "bizkit_mail_settings.test"
	smtp := func(user, extra string) string {
		return fmt.Sprintf(`
resource "bizkit_mail_settings" "test" {
  from_name    = "Acme"
  from_address = "hello@acme.test"
  smtp = {
    host     = "127.0.0.1"
    port     = 2525
    security = "none"
    username = %q
    password = "s3cret"
  }
  %s
}
`, user, extra)
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		CheckDestroy: func(*terraform.State) error {
			got, err := testClient(t).GetMailSettings(context.Background())
			if err != nil {
				return err
			}
			if got.Settings != nil {
				return fmt.Errorf("destroy must delete the mail settings")
			}
			return nil
		},
		Steps: []resource.TestStep{
			{
				Config: smtp("mailer", ""),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(mail, "id", os.Getenv("BIZKIT_WORKSPACE_ID")),
					resource.TestCheckResourceAttr(mail, "smtp.port", "2525"),
					resource.TestCheckResourceAttr(mail, "smtp.password", "s3cret"),
					resource.TestCheckNoResourceAttr(mail, "reply_to"),
					resource.TestCheckNoResourceAttr(mail, "verified_at"),
					resource.TestCheckResourceAttrSet(mail, "webhook_url"),
				),
			},
			{
				Config: smtp("mailer2", `
  reply_to            = "support@acme.test"
  webhook_signing_key = "whsec"`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(mail, "smtp.username", "mailer2"),
					resource.TestCheckResourceAttr(mail, "reply_to", "support@acme.test"),
					resource.TestCheckResourceAttr(mail, "webhook_signing_key", "whsec"),
				),
			},
			{
				Config: `
resource "bizkit_mail_settings" "test" {
  from_name    = "Acme"
  from_address = "hello@mg.acme.test"
  mailgun = {
    domain  = "mg.acme.test"
    api_key = "key-123"
  }
}
`,
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckNoResourceAttr(mail, "smtp.host"),
					resource.TestCheckResourceAttr(mail, "mailgun.region", "us"),
					resource.TestCheckResourceAttr(mail, "mailgun.api_key", "key-123"),
					resource.TestCheckNoResourceAttr(mail, "webhook_signing_key"),
					resource.TestCheckNoResourceAttr(mail, "reply_to"),
					func(*terraform.State) error {
						got, err := testClient(t).GetMailSettings(context.Background())
						if err != nil {
							return err
						}
						if got.Settings.HasWebhookSigningKey {
							return fmt.Errorf("removing webhook_signing_key must delete it")
						}
						return nil
					},
				),
			},
			{
				ResourceName: mail, ImportState: true, ImportStateId: os.Getenv("BIZKIT_WORKSPACE_ID"), ImportStateVerify: true,
				ImportStateVerifyIgnore: []string{"mailgun.api_key"},
			},
		},
	})
}
