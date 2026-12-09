import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

/** Creates a feed with no verifier through the API, with the seeded write token. */
export async function createFeed(request: APIRequestContext, world: World, { name }: { name: string }) {
  const response = await request.post(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/feeds`,
    {
      headers: { Authorization: `Bearer ${world.write_token.secret}` },
      data: { name, verifier: { kind: 'none' } },
    },
  )
  if (!response.ok()) throw new Error(`creating a feed answered ${response.status()}: ${await response.text()}`)
  return (await response.json()) as { id: string; ingest_url: string }
}
