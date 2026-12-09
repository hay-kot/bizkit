resource "bizkit_script" "notify" {
  project_id  = bizkit_project.website.id
  target_kind = "forms.form"
  target_id   = bizkit_form.contact.id
  hook        = "forms.submission_created"
  name        = "Notify the team"
  source      = <<-JS
    export default function (input, ctx) {
      ctx.log("new submission");
    }
  JS

  # Saved test cases. Leave the attribute out to keep managing them in the UI.
  # expect_output only fits a hook point that uses the return value, such as feeds.verify.
  test_cases = [
    {
      name         = "logs the submission"
      input        = jsonencode({ form = { name = "Contact" }, fields = { email = "a@example.com" } })
      logs_contain = "new submission"
    },
  ]
}
