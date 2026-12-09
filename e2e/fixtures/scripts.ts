import type { APIRequestContext } from '@playwright/test'

import type { World } from './personas'

const SOURCE = 'export default function (input, ctx) {\n  ctx.log("seen")\n}\n'

export type Owner = { kind: 'forms.form' | 'feeds.feed'; id: string }

const scriptsUrl = (world: World) =>
  `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/scripts`

/** Creates a script on one of an item's hook points through the API, with the seeded write token. */
export async function createScript(
  request: APIRequestContext,
  world: World,
  { owner, hook, name, source = SOURCE }: { owner: Owner; hook: string; name: string; source?: string },
) {
  const response = await request.post(scriptsUrl(world), {
    headers: { Authorization: `Bearer ${world.write_token.secret}` },
    data: { target_kind: owner.kind, target_id: owner.id, hook, name, source },
  })
  if (!response.ok()) throw new Error(`creating a script answered ${response.status()}: ${await response.text()}`)
  return (await response.json()) as { id: string }
}

/** The scripts an item owns, as the API lists them. */
export async function listScripts(request: APIRequestContext, world: World, owner: Owner) {
  const response = await request.get(scriptsUrl(world), {
    headers: { Authorization: `Bearer ${world.write_token.secret}` },
    params: { target_kind: owner.kind, target_id: owner.id },
  })
  if (!response.ok()) throw new Error(`listing scripts answered ${response.status()}: ${await response.text()}`)
  return ((await response.json()) as { items: { id: string; hook: string }[] }).items
}

/** Sets a project secret through the API. */
export async function putSecret(request: APIRequestContext, world: World, name: string, value: string) {
  const response = await request.put(
    `/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}/secrets/${name}`,
    { headers: { Authorization: `Bearer ${world.write_token.secret}` }, data: { value } },
  )
  if (!response.ok()) throw new Error(`setting a secret answered ${response.status()}: ${await response.text()}`)
}

export type SinkRequest = { method: string; headers: unknown; body: string }

/** The requests the capture sink named `name` has received. */
export async function sinkRequests(baseURL: string, name: string): Promise<SinkRequest[]> {
  const response = await fetch(`${baseURL}/__test/sink/${name}`)
  const { requests } = (await response.json()) as { requests: SinkRequest[] }
  return requests
}
