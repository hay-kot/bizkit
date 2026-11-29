# The dev stack's demo workspace configuration, applied by
# scripts/seed-dev.sh through the provider in terraform-provider-bizkit.
# `bizkit dev seed-demo` runs after it and adds sample data (submissions,
# requests, contacts, events) to these rows by name, so keep the names in
# step with the module seeds.

terraform {
  required_providers {
    bizkit = {
      source = "hay-kot/bizkit"
    }
  }
}

# Endpoint, key and workspace come from BIZKIT_* in the stack's demo.env.
provider "bizkit" {}

locals {
  projects = {
    website = "Website"
    docs    = "Docs"
    # The dev stack reports its own usage here (self_usage in dev/bizkit.yaml).
    bizkit = "bizkit usage"
  }
  demo_inbox = ["demo@bizkit.test"]
}

resource "bizkit_project" "this" {
  for_each = local.projects
  slug     = each.key
  name     = each.value
}

resource "bizkit_form" "contact" {
  project_id    = bizkit_project.this["website"].id
  name          = "Contact"
  notify_emails = local.demo_inbox
  fields = [
    { name = "name", label = "Name", kind = "text", required = true },
    { name = "email", label = "Email", kind = "email", required = true },
    { name = "message", label = "Message", kind = "text", required = true },
  ]
}

resource "bizkit_form" "newsletter" {
  project_id    = bizkit_project.this["website"].id
  name          = "Newsletter"
  bot_check     = "challenge"
  notify_emails = local.demo_inbox
}

resource "bizkit_webhook_endpoint" "stripe" {
  project_id = bizkit_project.this["website"].id
  name       = "Stripe"
}

resource "bizkit_webhook_endpoint" "github" {
  project_id = bizkit_project.this["website"].id
  name       = "GitHub"
}

resource "bizkit_mailing_list" "newsletter" {
  project_id  = bizkit_project.this["website"].id
  name        = "Newsletter"
  description = "Product news, about once a month."
  footer      = "Tallyho, 1 Main Street, Springfield"
  archive     = true
  form_ids    = [bizkit_form.contact.id]
}

resource "bizkit_mailing_list" "updates" {
  project_id    = bizkit_project.this["website"].id
  name          = "Product updates"
  description   = "Release notes, when a version ships."
  footer        = "Tallyho, 1 Main Street, Springfield"
  double_opt_in = false
}

# Analytics. The seed adds events and people to these rows and skips its
# own site, goal, funnel and insight rows once they exist, so keep the
# names in step with crates/bizkit-analytics/src/seed.rs and seed/usage.rs.

resource "bizkit_analytics_site" "website" {
  project_id    = bizkit_project.this["website"].id
  identity_mode = "after_identify"
  # localhost is the demo site (`bizkit dev demo-site`).
  hostnames = ["example.com", "www.example.com", "localhost"]
}

resource "bizkit_analytics_site" "docs" {
  project_id = bizkit_project.this["docs"].id
}

resource "bizkit_analytics_site" "bizkit" {
  project_id    = bizkit_project.this["bizkit"].id
  identity_mode = "always"
}

resource "bizkit_analytics_goal" "signup" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Signup"
  kind       = "event"
  match      = "signup_completed"
}

resource "bizkit_analytics_goal" "pricing" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Viewed pricing"
  kind       = "page"
  match      = "/pricing"
}

resource "bizkit_analytics_funnel" "signup" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Signup"
  steps = [
    { kind = "page", match = "/" },
    { kind = "page", match = "/pricing" },
    { kind = "event", match = "signup_started" },
    { kind = "event", match = "signup_completed" },
  ]
}

resource "bizkit_analytics_funnel" "onboarding" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Onboarding"
  steps = [
    { kind = "event", match = "signup_completed" },
    { kind = "event", match = "project_created" },
    { kind = "event", match = "invite_sent" },
    { kind = "event", match = "report_viewed" },
  ]
}

locals {
  # Insights by "<project>/<key>", with the tile width on the project's
  # dashboard.
  insights = {
    "website/token_holders" = {
      project = "website", name = "Token holders", width = 4, display = "auto"
      query = {
        kind      = "people"
        filters   = [{ key = "api_tokens", op = "gt", value = 0 }]
        breakdown = { source = "trait", key = "plan" }
      }
    }
    "website/share_opening" = {
      project = "website", name = "Share opening projects", width = 8, display = "number"
      query   = { kind = "events", event = "project_opened", measure = "share" }
    }
    "website/opened_per_user" = {
      project = "website", name = "Projects opened per user", width = 6, display = "auto"
      query   = { kind = "events", event = "project_opened", measure = "per_user" }
    }
    "website/growth" = {
      project = "website", name = "Weekly growth", width = 12, display = "auto"
      query   = { kind = "events", event = "project_opened", measure = "lifecycle", interval = "week" }
    }
    "website/signups_by_plan" = {
      project = "website", name = "Signups by plan", width = 6, display = "line"
      query = {
        kind      = "events"
        event     = "signup_completed"
        breakdown = { source = "property", key = "plan" }
      }
    }
    "website/onboarding_funnel" = {
      project = "website", name = "Onboarding funnel", width = 6, display = "auto"
      query = {
        kind        = "funnel"
        window_days = 7
        steps = [
          { kind = "event", match = "signup_completed" },
          { kind = "event", match = "project_created" },
          { kind = "event", match = "invite_sent" },
          { kind = "event", match = "report_viewed" },
        ]
      }
    }
    "website/weekly_retention" = {
      project = "website", name = "Weekly retention", width = 6, display = "auto"
      query   = { kind = "retention", event = "project_opened" }
    }
    "bizkit/key_holders" = {
      project = "bizkit", name = "API key holders", width = 4, display = "auto"
      query = {
        kind      = "people"
        filters   = [{ key = "api_keys", op = "gt", value = 0 }]
        breakdown = { source = "trait", key = "api_keys" }
      }
    }
    "bizkit/share_creating_keys" = {
      project = "bizkit", name = "Share creating API keys", width = 8, display = "bar"
      query   = { kind = "events", event = "api_key_created", measure = "share" }
    }
    "bizkit/sign_ins" = {
      project = "bizkit", name = "Sign-ins", width = 12, display = "auto"
      query   = { kind = "events", event = "signed_in", measure = "users" }
    }
  }
  # Tiles in layout order: each row fills 12 columns.
  dashboards = {
    website = {
      name  = "API adoption"
      tiles = ["website/token_holders", "website/share_opening", "website/opened_per_user", "website/signups_by_plan", "website/growth", "website/onboarding_funnel", "website/weekly_retention"]
    }
    bizkit = {
      name  = "bizkit usage"
      tiles = ["bizkit/key_holders", "bizkit/share_creating_keys", "bizkit/sign_ins"]
    }
  }
  analytics_sites = {
    website = bizkit_analytics_site.website
    bizkit  = bizkit_analytics_site.bizkit
  }
}

resource "bizkit_analytics_insight" "this" {
  for_each   = local.insights
  project_id = local.analytics_sites[each.value.project].project_id
  name       = each.value.name
  display    = each.value.display
  query      = jsonencode(each.value.query)
}

resource "bizkit_analytics_dashboard" "this" {
  for_each   = local.dashboards
  project_id = local.analytics_sites[each.key].project_id
  name       = each.value.name
  tiles = [
    for key in each.value.tiles :
    { insight_id = bizkit_analytics_insight.this[key].id, width = local.insights[key].width }
  ]
}

# Mailing sequences. The mailing seed adds sample runs to a Welcome series
# that has none, by step position, so keep the steps in step with STEPS
# in crates/bizkit-mailing/src/seed.rs.

resource "bizkit_mailing_sequence" "welcome" {
  list_id  = bizkit_mailing_list.newsletter.id
  name     = "Welcome series"
  trigger  = "on_join"
  tracking = true
  goal_id  = bizkit_analytics_goal.signup.id
  steps = [
    {
      delay_hours = 0
      subject     = "Welcome to Tallyho"
      body_md     = "Hi {{ name }},\n\nThanks for joining. Over the next week we'll send two short notes to help you count what matters.\n\nThe Tallyho team"
    },
    {
      delay_hours = 48
      subject     = "Count anything in three steps"
      body_md     = "Hi {{ name }},\n\n1. Make a tally\n2. Share the link\n3. Watch the numbers climb\n\n[Open Tallyho](https://example.com/app)"
    },
    {
      delay_hours = 120
      subject     = "Teams, exports and what's next"
      body_md     = "Hi {{ name }},\n\nInvite your team, export to **CSV**, and tell us what to build next by replying to this mail."
    },
  ]
}

# Extension scripts. Sources and test cases live in scripts/, which the
# extensions seed reads too (crates/bizkit-extensions/src/seed.rs).

locals {
  scripts = {
    "post_to_discord" = {
      name = "Post to Discord", file = "post-to-discord", hook = "forms.submission_created", targets = []
    }
    "block_casino_spam" = {
      name = "Block casino spam", file = "block-casino-spam", hook = "forms.pre_validate", targets = [bizkit_form.contact.id]
    }
    "email_new_leads" = {
      name = "Email new leads", file = "email-new-leads", hook = "forms.submission_created", targets = [bizkit_form.contact.id]
    }
    "log_stripe_events" = {
      name = "Log Stripe events", file = "log-stripe-events", hook = "webhooks.request_received", targets = [bizkit_webhook_endpoint.stripe.id]
    }
    "welcome_new_signups" = {
      name = "Welcome new signups", file = "welcome-new-signups", hook = "analytics.goal_converted", targets = [bizkit_analytics_goal.signup.id]
    }
  }
}

resource "bizkit_extension_script" "this" {
  for_each   = local.scripts
  project_id = bizkit_project.this["website"].id
  name       = each.value.name
  hook       = each.value.hook
  target_ids = each.value.targets
  source     = file("${path.module}/scripts/${each.value.file}.js")
  tests      = jsonencode(jsondecode(file("${path.module}/scripts/${each.value.file}.tests.json")))
}

# Every feature stays on in the demo: a feature turned off in the UI comes
# back on at the next seed.
resource "bizkit_workspace_features" "this" {
  disabled = []
}
