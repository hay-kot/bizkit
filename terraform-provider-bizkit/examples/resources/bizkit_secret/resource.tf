resource "bizkit_secret" "github_webhook" {
  project_id = bizkit_project.website.id
  name       = "GITHUB_WEBHOOK_SECRET"
  value      = var.github_webhook_secret
}

variable "github_webhook_secret" {
  type      = string
  sensitive = true
}
