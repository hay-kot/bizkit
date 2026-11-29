package provider

import (
	"fmt"
	"regexp"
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
  project_id = bizkit_analytics_site.test.project_id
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

func funnelConfig(name, steps, extra string) string {
	return fmt.Sprintf(`
resource "bizkit_analytics_funnel" "test" {
  project_id = bizkit_analytics_site.test.project_id
  name       = %q
  steps      = %s
  %s
}
`, name, steps, extra)
}

func TestAccAnalyticsFunnel(t *testing.T) {
	slug := "tfacc-" + uniq()
	const funnel = "bizkit_analytics_funnel.test"
	two := `[{ kind = "page", match = "/" }, { kind = "event", match = "signup_completed" }]`
	three := `[{ kind = "page", match = "/blog/*" }, { kind = "page", match = "/pricing" }, { kind = "event", match = "signup_completed" }]`
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: analyticsConfig(slug, "", funnelConfig("Signup", two, "")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(funnel, "window_days", "7"),
					resource.TestCheckResourceAttr(funnel, "steps.#", "2"),
					resource.TestCheckResourceAttr(funnel, "steps.1.match", "signup_completed"),
				),
			},
			{
				Config: analyticsConfig(slug, "", funnelConfig("Signup from blog", three, "window_days = 30")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(funnel, "name", "Signup from blog"),
					resource.TestCheckResourceAttr(funnel, "window_days", "30"),
					resource.TestCheckResourceAttr(funnel, "steps.#", "3"),
					resource.TestCheckResourceAttr(funnel, "steps.0.match", "/blog/*"),
				),
			},
			{ResourceName: funnel, ImportState: true, ImportStateVerify: true},
			{
				Config: analyticsConfig(slug, "", funnelConfig("Signup", two, "")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(funnel, "window_days", "7"),
					resource.TestCheckResourceAttr(funnel, "steps.#", "2"),
				),
			},
		},
	})
}

func insightConfig(name, query, extra string) string {
	return fmt.Sprintf(`
resource "bizkit_analytics_insight" "test" {
  project_id = bizkit_analytics_site.test.project_id
  name       = %q
  query      = jsonencode(%s)
  %s
}
`, name, query, extra)
}

func TestAccAnalyticsInsight(t *testing.T) {
	slug := "tfacc-" + uniq()
	const insight = "bizkit_analytics_insight.test"
	// filters = [], measure = null and the integer 0 come back from the
	// server left out or as 0.0; none of them may show a diff.
	people := `{ kind = "people", measure = null, filters = [{ key = "api_tokens", op = "gt", value = 0 }],
    breakdown = { source = "trait", key = "plan" } }`
	events := `{ kind = "events", event = "project_opened", measure = "share", filters = [], interval = "week" }`
	// A funnel without window_days and a retention insight without an
	// event: the server keeps both left out, so neither may show a diff.
	funnel := `{ kind = "funnel", steps = [{ kind = "page", match = "/pricing" },
    { kind = "event", match = "signup_completed" }] }`
	retention := `{ kind = "retention" }`
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: analyticsConfig(slug, "", insightConfig("Token holders", people, "")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(insight, "range", "30d"),
					resource.TestCheckResourceAttr(insight, "display", "auto"),
				),
			},
			{
				Config: analyticsConfig(slug, "", insightConfig("Share opening projects", events, `
  range   = "7d"
  display = "number"`)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(insight, "name", "Share opening projects"),
					resource.TestCheckResourceAttr(insight, "range", "7d"),
					resource.TestCheckResourceAttr(insight, "display", "number"),
					resource.TestMatchResourceAttr(insight, "query", regexp.MustCompile(`"interval":"week"`)),
				),
			},
			// Import reads the server's form, which drops filters = [].
			{ResourceName: insight, ImportState: true, ImportStateVerify: true, ImportStateVerifyIgnore: []string{"query"}},
			{
				Config: analyticsConfig(slug, "", insightConfig("Share opening projects", events, "")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(insight, "range", "30d"),
					resource.TestCheckResourceAttr(insight, "display", "auto"),
				),
			},
			{
				Config: analyticsConfig(slug, "", insightConfig("Pricing to signup", funnel, "")),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(insight, "name", "Pricing to signup"),
					resource.TestMatchResourceAttr(insight, "query", regexp.MustCompile(`"kind":"funnel"`)),
				),
			},
			{
				Config: analyticsConfig(slug, "", insightConfig("Weekly retention", retention, "")),
				Check:  resource.TestMatchResourceAttr(insight, "query", regexp.MustCompile(`"kind":"retention"`)),
			},
		},
	})
}

func dashboardConfig(tiles string) string {
	return `
resource "bizkit_analytics_insight" "a" {
  project_id = bizkit_analytics_site.test.project_id
  name       = "Sign-ins"
  query      = jsonencode({ kind = "events", event = "signed_in", measure = "users" })
}

resource "bizkit_analytics_insight" "b" {
  project_id = bizkit_analytics_site.test.project_id
  name       = "Signups"
  query      = jsonencode({ kind = "events", event = "signup_completed" })
}

resource "bizkit_analytics_dashboard" "test" {
  project_id = bizkit_analytics_site.test.project_id
  name       = "Adoption"
  ` + tiles + `
}
`
}

func TestAccAnalyticsDashboard(t *testing.T) {
	slug := "tfacc-" + uniq()
	const board = "bizkit_analytics_dashboard.test"
	resource.Test(t, resource.TestCase{
		PreCheck:                 func() { testAccPreCheck(t) },
		ProtoV6ProviderFactories: protoV6ProviderFactories,
		Steps: []resource.TestStep{
			{
				Config: analyticsConfig(slug, "", dashboardConfig(`tiles = [
    { insight_id = bizkit_analytics_insight.a.id, width = 4 },
    { insight_id = bizkit_analytics_insight.b.id, width = 8 },
  ]`)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttr(board, "tiles.#", "2"),
					resource.TestCheckResourceAttrPair(board, "tiles.0.insight_id", "bizkit_analytics_insight.a", "id"),
					resource.TestCheckResourceAttr(board, "tiles.1.width", "8"),
				),
			},
			{
				Config: analyticsConfig(slug, "", dashboardConfig(`tiles = [
    { insight_id = bizkit_analytics_insight.b.id, width = 12 },
    { insight_id = bizkit_analytics_insight.a.id, width = 6 },
  ]`)),
				Check: resource.ComposeAggregateTestCheckFunc(
					resource.TestCheckResourceAttrPair(board, "tiles.0.insight_id", "bizkit_analytics_insight.b", "id"),
					resource.TestCheckResourceAttr(board, "tiles.0.width", "12"),
					resource.TestCheckResourceAttr(board, "tiles.1.width", "6"),
				),
			},
			{ResourceName: board, ImportState: true, ImportStateVerify: true},
			{
				Config: analyticsConfig(slug, "", dashboardConfig("")),
				Check:  resource.TestCheckResourceAttr(board, "tiles.#", "0"),
			},
		},
	})
}
