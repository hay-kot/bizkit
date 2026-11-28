variable "smtp_password" {
  type      = string
  sensitive = true
}

resource "bizkit_mail_settings" "this" {
  from_name    = "Acme"
  from_address = "hello@acme.example"
  reply_to     = "support@acme.example"

  smtp = {
    host     = "smtp.acme.example"
    port     = 587
    security = "starttls"
    username = "mailer"
    password = var.smtp_password
  }
}
