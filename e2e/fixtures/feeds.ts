import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

/** Creates a feed through the API, with the seeded write token. It has no verifier unless `githubSecret` or `verifier` gives one. */
export async function createFeed(
  request: APIRequestContext,
  world: World,
  { name, githubSecret, verifier: given }: { name: string; githubSecret?: string; verifier?: object },
) {
  const verifier = given ?? (githubSecret ? { preset: 'github', secrets: [githubSecret] } : { kind: 'none' })
  const response = await request.post(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/feeds`,
    {
      headers: { Authorization: `Bearer ${world.write_token.secret}` },
      data: { name, verifier },
    },
  )
  if (!response.ok()) throw new Error(`creating a feed answered ${response.status()}: ${await response.text()}`)
  return (await response.json()) as { id: string; ingest_url: string }
}

/** Makes a feed store a form's inbox submissions, through the API with the seeded write token. */
export async function mirrorForm(request: APIRequestContext, world: World, feedId: string, formId: string) {
  const response = await request.put(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/feeds/${feedId}/sources/forms.form/${formId}`,
    { headers: { Authorization: `Bearer ${world.write_token.secret}` } },
  )
  if (!response.ok()) throw new Error(`mirroring a form answered ${response.status()}: ${await response.text()}`)
}
