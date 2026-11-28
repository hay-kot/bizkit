resource "bizkit_mailing_sequence" "welcome" {
  list_id  = bizkit_mailing_list.newsletter.id
  name     = "Welcome series"
  trigger  = "on_join"
  tracking = true
  goal_id  = bizkit_analytics_goal.signup.id

  # Add new steps at the end: steps keep their identity by position.
  steps = [
    { delay_hours = 0, subject = "Welcome aboard", body_md = "Hi {{ name }}, thanks for joining." },
    { delay_hours = 48, subject = "Getting started", body_md = "Here is how to set up your first project." },
  ]
}
