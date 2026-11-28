resource "bizkit_extension_script" "notify" {
  project_id = bizkit_project.website.id
  hook       = "forms.submission_created"
  name       = "Post to Slack"
  source     = file("${path.module}/scripts/notify.js")
  target_ids = [bizkit_form.contact.id]

  tests = jsonencode([
    {
      name = "Posts a submission"
      input = {
        form       = { id = "form-1", name = "Contact", project_id = "project-1" }
        submission = { id = "sub-1", created_at = "2026-01-01T00:00:00Z", data = { email = "ada@example.com" } }
      }
    },
  ])
}
