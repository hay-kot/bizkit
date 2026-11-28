// Emails each submission to the team. Change `to` to your address.
export default function (input, ctx) {
  const { form, submission } = input
  const lines = Object.entries(submission.data).map(([field, value]) => `${field}: ${value}`)
  ctx.mail.send({
    to: 'demo@bizkit.test',
    subject: `New ${form.name} submission`.slice(0, 200),
    text: lines.join('\n'),
  })
  return { sent: 1 }
}
