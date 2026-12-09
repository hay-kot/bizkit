import { createHmac } from 'node:crypto'

const hmac = (key: string | Buffer, text: string) => createHmac('sha256', key).update(text)

/** The `Stripe-Signature` header: `t=<unix>,v1=<hex hmac of "<t>.<body>">`. */
export function stripeSignature(secret: string, body: string, at = Math.floor(Date.now() / 1000)) {
  return `t=${at},v1=${hmac(secret, `${at}.${body}`).digest('hex')}`
}

/**
 * The three Standard Webhooks headers. The signing key is the base64 part of a `whsec_` secret; the signature
 * is `v1,<base64 hmac of "<id>.<timestamp>.<body>">`.
 */
export function standardWebhooksHeaders(secret: string, body: string, id: string, at = Math.floor(Date.now() / 1000)) {
  const key = Buffer.from(secret.replace(/^whsec_/, ''), 'base64')
  return {
    'webhook-id': id,
    'webhook-timestamp': String(at),
    'webhook-signature': `v1,${hmac(key, `${id}.${at}.${body}`).digest('base64')}`,
  }
}

/** A GitHub `X-Hub-Signature-256` value. */
export const githubSignature = (secret: string, body: string) => `sha256=${hmac(secret, body).digest('hex')}`
