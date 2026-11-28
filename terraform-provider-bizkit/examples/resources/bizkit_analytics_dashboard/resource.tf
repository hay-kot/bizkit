resource "bizkit_analytics_dashboard" "adoption" {
  project_id = bizkit_analytics_site.website.project_id
  name       = "API adoption"
  tiles = [
    { insight_id = bizkit_analytics_insight.token_holders.id, width = 4 },
    { insight_id = bizkit_analytics_insight.signups_by_plan.id, width = 8 },
  ]
}
