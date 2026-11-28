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
