variable "slack_webhook_url" {
  type      = string
  sensitive = true
}

resource "bizkit_extension_secret" "slack" {
  project_id = bizkit_project.website.id
  name       = "SLACK_WEBHOOK_URL"
  value      = var.slack_webhook_url
}
