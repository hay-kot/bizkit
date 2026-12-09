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
}
