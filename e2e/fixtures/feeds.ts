import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

/** Creates a feed through the API, with the seeded write token. It has no verifier unless `githubSecret` names one. */
export async function createFeed(
  request: APIRequestContext,
  world: World,
  { name, githubSecret }: { name: string; githubSecret?: string },
) {
  const verifier = githubSecret ? { preset: 'github', secrets: [githubSecret] } : { kind: 'none' }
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
