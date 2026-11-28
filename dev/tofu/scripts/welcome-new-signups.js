// Emails the team about each new signup. Visitors who never called
// identify have no person, so the script skips them.
export default function (input, ctx) {
  const { goal, event, person } = input
  if (!person) {
    ctx.log(`Anonymous ${goal.name} conversion on ${event.path ?? event.name}`)
    return { sent: 0 }
  }
  const who = person.traits.email ?? person.user_id
  ctx.mail.send({
    to: 'demo@bizkit.test',
    subject: `New ${goal.name}: ${who}`.slice(0, 200),
    text: `${who} reached ${goal.name} (plan: ${event.props.plan ?? 'unknown'}).`,
  })
  return { sent: 1 }
}
