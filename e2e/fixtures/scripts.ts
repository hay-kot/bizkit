import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

const SOURCE = 'export default function (input, ctx) {\n  ctx.log("seen")\n}\n'

/** Creates the project's `test.event` script through the API, with the seeded write token. */
export async function createScript(
  request: APIRequestContext,
  world: World,
  { name, source = SOURCE }: { name: string; source?: string },
) {
  const response = await request.post(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/scripts`,
    {
      headers: { Authorization: `Bearer ${world.write_token.secret}` },
      data: { target_kind: 'test.thing', target_id: world.project.id, hook: 'test.event', name, source },
    },
  )
  if (!response.ok()) throw new Error(`creating a script answered ${response.status()}: ${await response.text()}`)
  return (await response.json()) as { id: string }
}

/** Fires a `test.event`: its payload becomes the input of the project's scripts on that point. */
export async function fireTestEvent(baseURL: string, world: World, payload: unknown) {
  const response = await fetch(
    `${baseURL}/__test/hooks/workspaces/${world.workspace.id}/projects/${world.project.id}/fire`,
    { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(payload) },
  )
  if (response.status !== 204) throw new Error(`firing an event answered ${response.status}`)
}

export type SinkRequest = { method: string; headers: unknown; body: string }

/** The requests the capture sink named `name` has received. */
export async function sinkRequests(baseURL: string, name: string): Promise<SinkRequest[]> {
  const response = await fetch(`${baseURL}/__test/sink/${name}`)
  const { requests } = (await response.json()) as { requests: SinkRequest[] }
  return requests
}
