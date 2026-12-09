terraform {
  required_providers {
    bizkit = {
      source = "hay-kot/bizkit"
    }
  }
}

# The endpoint, token and workspace come from BIZKIT_ENDPOINT, BIZKIT_TOKEN
# and BIZKIT_WORKSPACE_ID.
provider "bizkit" {}

# An API token can't delete projects, so the example uses one that exists.
variable "project_slug" {
  type = string
}

variable "webhook_secret" {
  type      = string
  sensitive = true
  default   = "whsec-example-not-a-secret"
}

data "bizkit_workspace" "current" {}

data "bizkit_project" "site" {
  slug = var.project_slug
}

resource "bizkit_secret" "webhook" {
  project_id = data.bizkit_project.site.id
  name       = "EXAMPLE_WEBHOOK_SECRET"
  value      = var.webhook_secret
}

resource "bizkit_form" "contact" {
  project_id   = data.bizkit_project.site.id
  name         = "Example contact"
  bot_check    = "challenge"
  redirect_url = "https://example.com/thanks"

  fields = [
    { name = "email", kind = "email", required = true },
    { name = "message", label = "Message", kind = "text", required = true, max_length = 2000 },
    { name = "topic", kind = "choice", options = ["sales", "support"] },
  ]
}

resource "bizkit_feed" "github" {
  project_id     = data.bizkit_project.site.id
  name           = "Example GitHub"
  retention_days = 30

  verifier = {
    preset  = "github"
    secrets = [bizkit_secret.webhook.name]
  }
}

resource "bizkit_feed" "custom" {
  project_id    = data.bizkit_project.site.id
  name          = "Example custom sender"
  event_id_from = { header = "X-Delivery-Id" }

  verifier = {
    config = jsonencode({
      kind      = "hmac_body"
      header    = "X-Signature"
      algorithm = "sha256"
      encoding  = "hex"
      secrets   = [bizkit_secret.webhook.name]
    })
  }
}

resource "bizkit_feed" "scripted" {
  project_id = data.bizkit_project.site.id
  name       = "Example scripted verifier"
  verifier   = { config = jsonencode({ kind = "script" }) }
}

resource "bizkit_script" "notify" {
  project_id  = data.bizkit_project.site.id
  target_kind = "forms.form"
  target_id   = bizkit_form.contact.id
  hook        = "forms.submission_created"
  name        = "Log the submission"
  source      = <<-JS
    export default function (input, ctx) {
      ctx.log("new submission");
    }
  JS

  test_cases = [
    {
      name         = "logs the submission"
      input        = jsonencode({ form = { name = "Contact" }, fields = {} })
      logs_contain = "new submission"
    },
  ]
}

resource "bizkit_script" "verify" {
  project_id  = data.bizkit_project.site.id
  target_kind = "feeds.feed"
  target_id   = bizkit_feed.scripted.id
  hook        = "feeds.verify"
  source      = <<-JS
    export default function (input, ctx) {
      return { accept: true };
    }
  JS

  test_cases = [
    {
      name          = "accepts a delivery"
      input         = jsonencode({ request = { method = "POST", headers = {} } })
      expect_output = jsonencode({ accept = true })
    },
  ]
}

output "workspace" {
  value = data.bizkit_workspace.current.slug
}

output "form_endpoint" {
  value = bizkit_form.contact.endpoint
}

output "github_ingest_url" {
  value     = bizkit_feed.github.ingest_url
  sensitive = true
}
