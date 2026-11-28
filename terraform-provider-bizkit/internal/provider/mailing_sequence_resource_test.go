package provider

import (
	"context"
	"fmt"
	"os"
	"testing"

	"github.com/hashicorp/terraform-plugin-testing/helper/resource"
	"github.com/hashicorp/terraform-plugin-testing/terraform"

	"github.com/hay-kot/bizkit/terraform-provider-bizkit/internal/client"
)

// testClient talks to the acceptance server, for checks the state can't
// answer.
func testClient(t *testing.T) *client.Client {
	t.Helper()
	c, err := client.New(os.Getenv("BIZKIT_ENDPOINT"), os.Getenv("BIZKIT_API_KEY"), os.Getenv("BIZKIT_WORKSPACE_ID"), nil)
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func sequenceConfig(slug, sequence string) string {
	return fmt.Sprintf(`
resource "bizkit_project" "test" {
  slug = %q
  name = "Sequences"
}

resource "bizkit_analytics_site" "test" {
  project_id = bizkit_project.test.id
}

resource "bizkit_analytics_goal" "signup" {
  project_id = bizkit_analytics_site.test.project_id
  name       = "Signup"
  kind       = "event"
  match      = "signup_completed"
}

resource "bizkit_mailing_list" "test" {
  project_id = bizkit_project.test.id
  name       = "Newsletter"
}

resource "bizkit_mailing_sequence" "test" {
  list_id = bizkit_mailing_list.test.id
  %s
}
`, slug, sequence)
}

func TestAccMailingSequence(t *testing.T) {
	slug := "tfacc-" + uniq()
	const seq = "bizkit_mailing_sequence.test"
	var stepIDs []string
	liveSteps := func(s *terraform.State) ([]client.SequenceStep, error) {
		got, err := testClient(t).GetSequence(context.Background(), s.RootModule().Resources[seq].Primary.ID)
		if err != nil {
			return nil, err
		}
		return got.Steps, nil
	}
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: sequenceConfig(slug, `
  name    = "Welcome"
  trigger = "on_join"
  steps = [
    { delay_hours = 0, subject = "Welcome", body_md = "Hi {{ name }}" },
    { delay_hours = 24, subject = "Day one" },
  ]`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(seq, "enabled", "true"),
					resource.TestCheckResourceAttr(seq, "tracking", "false"),
					resource.TestCheckResourceAttr(seq, "goal_window_days", "30"),
					resource.TestCheckNoResourceAttr(seq, "goal_id"),
					resource.TestCheckResourceAttr(seq, "steps.#", "2"),
					resource.TestCheckResourceAttr(seq, "steps.1.body_md", ""),
					func(s *terraform.State) error {
						steps, err := liveSteps(s)
						if err != nil {
							return err
						}
						stepIDs = []string{steps[0].ID, steps[1].ID}
						return nil
					},
				),
			},
			{
				Config: sequenceConfig(slug, `
  name             = "Welcome series"
  trigger          = "manual"
  enabled          = false
  tracking         = true
  goal_id          = bizkit_analytics_goal.signup.id
  goal_window_days = 14
  steps = [
    { delay_hours = 0, subject = "Welcome aboard", body_md = "Hi {{ name }}" },
    { delay_hours = 48, subject = "Day two" },
    { delay_hours = 72, subject = "Tips" },
  ]`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(seq, "name", "Welcome series"),
					resource.TestCheckResourceAttr(seq, "trigger", "manual"),
					resource.TestCheckResourceAttr(seq, "enabled", "false"),
					resource.TestCheckResourceAttr(seq, "tracking", "true"),
					resource.TestCheckResourceAttrPair(seq, "goal_id", "bizkit_analytics_goal.signup", "id"),
					resource.TestCheckResourceAttr(seq, "goal_window_days", "14"),
					resource.TestCheckResourceAttr(seq, "steps.#", "3"),
					resource.TestCheckResourceAttr(seq, "steps.0.subject", "Welcome aboard"),
					func(s *terraform.State) error {
						steps, err := liveSteps(s)
						if err != nil {
							return err
						}
						if steps[0].ID != stepIDs[0] || steps[1].ID != stepIDs[1] {
							return fmt.Errorf("edited steps must keep their IDs: had %v, got %s, %s", stepIDs, steps[0].ID, steps[1].ID)
						}
						return nil
					},
				),
			},
			{ResourceName: seq, ImportState: true, ImportStateVerify: true},
			{
				Config: sequenceConfig(slug, `
  name    = "Welcome series"
  trigger = "manual"
  steps = [
    { delay_hours = 0, subject = "Welcome aboard", body_md = "Hi {{ name }}" },
  ]`),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(seq, "enabled", "true"),
					resource.TestCheckResourceAttr(seq, "tracking", "false"),
					resource.TestCheckNoResourceAttr(seq, "goal_id"),
					resource.TestCheckResourceAttr(seq, "goal_window_days", "30"),
					resource.TestCheckResourceAttr(seq, "steps.#", "1"),
					func(s *terraform.State) error {
						steps, err := liveSteps(s)
						if err != nil {
							return err
						}
						if len(steps) != 1 || steps[0].ID != stepIDs[0] {
							return fmt.Errorf("the first step must keep its ID %s, got %+v", stepIDs[0], steps)
						}
						return nil
					},
				),
			},
		},
	})
}
