import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('the Consume snippets read the feed: the curl loop URL and the MCP tool call both return the event', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const feed = await createFeed(page.request, world, { name: 'Agents read this' })
  const marker = `consume-${world.workspace.id}`
  const delivery = await fetch(`${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ marker }),
  })
  expect(delivery.status).toBe(200)

  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=consume`)
  const loop = (await page.getByLabel('curl loop').textContent())!
  const url = /"(http[^"]+)"/.exec(loop)![1]!.replace('$after', '0').replace('wait=25', 'wait=0')
  const headers = { Authorization: `Bearer ${world.read_token.secret}` }
  const read = await fetch(url, { headers })
  expect(read.status).toBe(200)
  expect(JSON.stringify(await read.json())).toContain(marker)

  const config = JSON.parse((await page.getByLabel('MCP client config').textContent())!) as {
    mcpServers: { bizkit: { url: string } }
  }
  expect(config.mcpServers.bizkit.url).toBe(`${new URL(url).origin}/mcp`)
  const tool = (await page.getByRole('main').locator('code', { hasText: /^feeds_events_list$/ }).first().textContent())!
  const args = JSON.parse((await page.getByLabel('Tool arguments').textContent())!) as object
  const called = await fetch(`${baseURL}/mcp`, {
    method: 'POST',
    headers: {
      ...headers,
      'content-type': 'application/json',
      accept: 'application/json, text/event-stream',
      'mcp-protocol-version': '2025-06-18',
    },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: { ...args, wait: 0 } } }),
  })
  expect(called.status).toBe(200)
  expect(await called.text()).toContain(marker)
  await expectCleanPage(page, errors)
})
