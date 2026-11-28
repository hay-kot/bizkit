resource "bizkit_analytics_insight" "signups_by_plan" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Signups by plan"
  range      = "30d"
  display    = "bar"
  query = jsonencode({
    kind      = "events"
    event     = "signup_completed"
    breakdown = { source = "property", key = "plan" }
    interval  = "week"
  })
}

resource "bizkit_analytics_insight" "token_holders" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "Token holders"
  query = jsonencode({
    kind    = "people"
    filters = [{ key = "api_tokens", op = "gt", value = 0 }]
  })
}
