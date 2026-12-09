import { createHash } from 'node:crypto'

import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

export type CreatedForm = { id: string; public_key: string; endpoint: string }

export type FieldDef = {
  name: string
  kind: 'text' | 'email' | 'url' | 'number' | 'choice'
  required?: boolean
  max_length?: number
  options?: string[]
  multiple?: boolean
}

/** Creates a form through the API, with the seeded write token. */
export async function createForm(request: APIRequestContext, world: World, { name, fields, bot_check }: { name: string; fields?: FieldDef[]; bot_check?: 'honeypot' | 'challenge' }) {
  const response = await request.post(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/forms`,
    { headers: { Authorization: `Bearer ${world.write_token.secret}` }, data: { name, fields, bot_check } },
  )
  if (!response.ok()) throw new Error(`creating a form answered ${response.status()}: ${await response.text()}`)
  return (await response.json()) as CreatedForm
}

/** Posts urlencoded fields to a form's public key, as a page's `<form>` would. */
export async function postSubmission(baseURL: string, publicKey: string, fields: Record<string, string>) {
  const response = await fetch(`${baseURL}/f/${publicKey}`, {
    method: 'POST',
    redirect: 'manual',
    headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams(fields),
  })
  if (response.status >= 400) throw new Error(`a submission answered ${response.status}`)
}

/** Posts JSON to a form's public key and answers with the status and the JSON body. */
export async function postJson(baseURL: string, publicKey: string, data: Record<string, unknown>) {
  const response = await fetch(`${baseURL}/f/${publicKey}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', accept: 'application/json' },
    body: JSON.stringify(data),
  })
  return { status: response.status, body: (await response.json()) as Record<string, unknown> }
}

/**
 * Solves an ALTCHA v1 challenge the way the widget does: find the number whose SHA-256 with the salt is the
 * challenge, then wrap the answer as the `altcha` field's base64 JSON.
 */
export async function solveChallenge(baseURL: string, publicKey: string): Promise<string> {
  const response = await fetch(`${baseURL}/f/${publicKey}/challenge`)
  if (!response.ok) throw new Error(`the challenge answered ${response.status}`)
  const challenge = (await response.json()) as {
    algorithm: string
    challenge: string
    maxnumber: number
    salt: string
    signature: string
  }
  for (let number = 0; number <= challenge.maxnumber; number++) {
    if (createHash('sha256').update(challenge.salt + number).digest('hex') === challenge.challenge) {
      const { algorithm, salt, signature } = challenge
      return Buffer.from(JSON.stringify({ algorithm, challenge: challenge.challenge, number, salt, signature })).toString('base64')
    }
  }
  throw new Error('no number solves the challenge')
}
