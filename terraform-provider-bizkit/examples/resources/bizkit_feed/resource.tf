# A known provider: a preset and the secrets that hold its key.
resource "bizkit_feed" "github" {
  project_id     = bizkit_project.website.id
  name           = "GitHub"
  retention_days = 30

  verifier = {
    preset  = "github"
    secrets = [bizkit_secret.github_webhook.name]
  }
}

# Any other sender: a full verifier config.
resource "bizkit_feed" "custom" {
  project_id    = bizkit_project.website.id
  name          = "Custom sender"
  event_id_from = { header = "X-Delivery-Id" }

  verifier = {
    config = jsonencode({
      kind      = "hmac_body"
      header    = "X-Signature"
      algorithm = "sha256"
      encoding  = "hex"
      secrets   = [bizkit_secret.github_webhook.name]
    })
  }
}

output "github_ingest_url" {
  value     = bizkit_feed.github.ingest_url
  sensitive = true
}
