resource "bizkit_analytics_site" "website" {
  project_id    = bizkit_project.website.id
  identity_mode = "after_identify"
  hostnames     = ["example.com", "www.example.com"]
}

# Add the snippet to every page.
output "snippet" {
  value = bizkit_analytics_site.website.snippet
}
