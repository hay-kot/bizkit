resource "bizkit_form" "contact" {
  project_id   = bizkit_project.website.id
  name         = "Contact"
  bot_check    = "challenge"
  min_fill_ms  = 3000
  redirect_url = "https://example.com/thanks"

  fields = [
    { name = "email", kind = "email", required = true },
    { name = "message", label = "Message", kind = "text", required = true, max_length = 2000 },
    { name = "topic", kind = "choice", options = ["sales", "support"] },
  ]
}
