import { expect, type APIRequestContext, type Locator, type Page } from '@playwright/test'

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
  return ((await response.json()) as { items: { id: string; hook: string; last_run?: { status: string } | null }[] }).items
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

/**
 * The script source box. A textarea shows until the editor chunk loads, so this waits for CodeMirror and
 * returns its content element, labelled "Source".
 */
export async function sourceBox(page: Page): Promise<Locator> {
  const box = page.locator('.code-editor[data-ready] .cm-content')
  await expect(box).toBeVisible()
  return box
}

/** Replaces the whole source, as a person who selects everything and types would. */
export async function fillSource(page: Page, text: string) {
  await (await sourceBox(page)).fill(text)
}

/** Asserts the source text: a string must match whole, a pattern must match somewhere. Line breaks count. */
export async function expectSource(page: Page, expected: string | RegExp) {
  await expect(await sourceBox(page)).toHaveText(expected, { useInnerText: true })
}

/** The source as it stands now. */
export async function readSource(page: Page): Promise<string> {
  return (await sourceBox(page)).evaluate((el) => (el as HTMLElement).innerText)
}

/** Makes the editor chunk fail to load, so the plain textarea stays. Returns a function that lets it load again. */
export async function blockEditorChunk(page: Page): Promise<() => Promise<void>> {
  const pattern = /\/assets\/codeMirror-[^/]*\.js(\?.*)?$/
  await page.route(pattern, (route) => route.abort())
  return () => page.unroute(pattern)
}
