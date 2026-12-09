import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

export type CreatedForm = { id: string; public_key: string; endpoint: string }

/** Creates a form through the API, with the seeded write token. */
export async function createForm(request: APIRequestContext, world: World, { name }: { name: string }) {
  const response = await request.post(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/forms`,
    { headers: { Authorization: `Bearer ${world.write_token.secret}` }, data: { name } },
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
