resource "bizkit_analytics_funnel" "signup" {
  project_id  = bizkit_analytics_site.website.project_id
  name        = "Signup"
  window_days = 7
  steps = [
    { kind = "page", match = "/" },
    { kind = "page", match = "/pricing" },
    { kind = "event", match = "signup_started" },
    { kind = "event", match = "signup_completed" },
  ]
}
