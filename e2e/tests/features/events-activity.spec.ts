import { readFile } from 'node:fs/promises'

import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('the activity table filters, expands, picks columns, exports and loads more', async ({
  page,
  playwright,
  world,
  baseURL,
}) => {
  const workspace = world.workspaces.main!.id
  const project = world.projects.site!.id
  const base = `/api/v1/workspaces/${workspace}/analytics`
  const api = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${world.api_keys.full!.token}` },
  })
  try {
    expect((await api.post(`${base}/site`, { data: { project_id: project } })).status()).toBe(201)
    // 52 ticks fill more than one page of 50, sent first so they are the oldest.
    const ticks = Array.from({ length: 52 }, (_, i) => ({ name: 'tick', user_id: 'ticker', props: { n: i } }))
    const events = [
      ...ticks,
      { name: '$identify', user_id: 'ada', traits: { email: 'ada@x.test' } },
      { name: 'signup', user_id: 'ada', url: 'https://x.test/signup', props: { plan: 'pro' } },
      { name: 'signup', user_id: 'bob', url: 'https://x.test/signup', props: { plan: 'free' } },
    ]
    const ingest = await api.post(`${base}/events`, { data: { project_id: project, events } })
    expect(ingest.status(), await ingest.text()).toBe(200)
    const hasEvents = async () => {
      const site = (await (await api.get(`${base}/site?project_id=${project}`)).json()) as { has_events: boolean }
      return site.has_events
    }
    await expect.poll(hasEvents).toBe(true)

    await page.goto(`/w/${workspace}/p/${project}/analytics/events`)
    const table = page.getByRole('table', { name: 'Recent events' })
    await expect(table.getByRole('link', { name: 'ada@x.test' })).toBeVisible()
    await expect(table.getByRole('link', { name: 'Open https://x.test/signup' }).first()).toBeVisible()

    // Load more brings the oldest ticks in, then goes away on the last page.
    await expect(table.getByRole('row')).toHaveCount(51)
    await page.getByRole('button', { name: 'Load more' }).click()
    await expect.poll(() => table.getByRole('row').count()).toBeGreaterThan(54)
    await expect(page.getByRole('button', { name: 'Load more' })).toBeHidden()

    // A property filter picked from the schema.
    await page.getByRole('button', { name: 'Add filter' }).click()
    const popover = page.getByRole('dialog', { name: 'Add filter' })
    await popover.getByRole('combobox', { name: 'Property' }).click()
    await page.getByRole('option', { name: /plan/ }).click()
    await popover.getByRole('combobox', { name: 'Value' }).click()
    await page.getByRole('option', { name: /pro/ }).click()
    await popover.getByRole('button', { name: 'Add filter' }).click()
    await expect(page).toHaveURL(/prop=plan(=|%3D)pro/)
    await expect(table.getByRole('row')).toHaveCount(2)

    // The row expands to every field and the props.
    await table.getByRole('button', { name: 'Show details' }).click()
    await expect(table).toContainText('User ID')
    await expect(table).toContainText('Server')
    await expect(table).toContainText('"plan": "pro"')
    await expect(table.getByRole('button', { name: 'Hide details' })).toHaveAttribute('aria-expanded', 'true')

    // An optional column, kept across a reload.
    await page.getByRole('button', { name: 'Columns' }).click()
    await page.getByRole('dialog', { name: 'Columns' }).getByLabel('Country').check()
    await expect(table.getByRole('columnheader', { name: 'Country' })).toBeVisible()
    await page.reload()
    await expect(table.getByRole('columnheader', { name: 'Country' })).toBeVisible()

    // Export writes the loaded rows.
    const [download] = await Promise.all([
      page.waitForEvent('download'),
      page.getByRole('button', { name: 'Export' }).click(),
    ])
    expect(download.suggestedFilename()).toMatch(/^events-\d{4}-\d{2}-\d{2}-\d{4}-\d{2}-\d{2}\.csv$/)
    const csv = await readFile((await download.path())!, 'utf8')
    const lines = csv.trimEnd().split('\r\n')
    expect(lines).toHaveLength(2)
    expect(lines[1]).toContain('ada@x.test')
    expect(lines[1]).toContain('https://x.test/signup')
  } finally {
    await api.dispose()
  }
})
