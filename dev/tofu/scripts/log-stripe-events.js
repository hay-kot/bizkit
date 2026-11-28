// Logs the type of each Stripe event the endpoint captures. With the
// STRIPE_WEBHOOK_SECRET secret set, it also checks the Stripe-Signature
// header (docs.stripe.com/webhooks#verify-manually).
export default function (input, ctx) {
  const type = input.request.json?.type ?? 'unknown'
  const secret = ctx.secrets.STRIPE_WEBHOOK_SECRET
  if (!secret) {
    ctx.log(`Stripe sent ${type}`)
    return { type }
  }
  const parts = (input.request.headers['stripe-signature'] ?? '').split(',').map((p) => p.split('='))
  const t = parts.find(([k]) => k === 't')?.[1]
  // Refuse replays: Stripe's tolerance is 5 minutes from the time it signed.
  const age = Date.parse(input.request.received_at) / 1000 - Number(t)
  const expected = crypto.hmac('sha256', secret, `${t}.${input.request.body}`)
  const verified = Math.abs(age) <= 300 &&
    parts.some(([k, v]) => k === 'v1' && crypto.timingSafeEqual(v, expected))
  ctx.log(`Stripe sent ${type}`, verified ? 'with a valid signature' : 'WITHOUT a valid signature')
  return { type, verified }
}
