import { createHmac, randomUUID } from 'node:crypto'

import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const SECRET = 'GITHUB_WEBHOOK_SECRET'
const SECRET_VALUE = 'whsec-feeds-e2e'

test('a signed GitHub delivery lands in the feed and reads back with an API token', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const project = `/w/${world.workspace.id}/p/${world.project.id}`

  await page.goto(`${project}/secrets`)
  await page.getByRole('button', { name: 'Set secret' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill(SECRET)
  await page.getByRole('dialog').getByLabel('value').fill(SECRET_VALUE)
  await page.getByRole('button', { name: 'Save secret' }).click()
  await expect(page.getByRole('row', { name: new RegExp(SECRET) })).toBeVisible()

  await page.getByRole('link', { name: 'Feeds', exact: true }).click()
  await expect(page).toHaveURL(`${project}/feeds`)
  await page.getByRole('button', { name: 'New feed' }).first().click()
  const dialog = page.getByRole('dialog', { name: 'New feed' })
  await dialog.getByLabel('name', { exact: true }).fill('Repo events')
  await expect(dialog.getByLabel('Verifier')).toHaveValue('github')
  await expect(dialog.getByLabel('Secret')).toHaveValue(SECRET)
  await dialog.getByRole('button', { name: 'Create feed' }).click()
  await expect(page.getByRole('heading', { name: 'Repo events' })).toBeVisible()
  const feedId = page.url().split('/').pop()!

  await page.getByRole('tab', { name: 'Setup' }).click()
  const shown = await page.getByLabel('Ingest URL').textContent()
  expect(shown).toContain('/in/')
  await expect(page.getByText(/secret = the value of/)).toContainText(SECRET)
  // The configured public URL may name another host than the test server; the key is what matters.
  const ingest = `${baseURL}/in/${shown!.split('/in/')[1]}`

  const delivery = randomUUID()
  const body = JSON.stringify({ ref: 'refs/heads/main', head_commit: { id: 'abc123' } })
  const sign = (secret: string) => `sha256=${createHmac('sha256', secret).update(body).digest('hex')}`
  const post = (signature: string) =>
    fetch(ingest, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        'x-github-event': 'push',
        'x-github-delivery': delivery,
        'x-hub-signature-256': signature,
      },
      body,
    })
  expect((await post(sign(SECRET_VALUE))).status).toBe(200)
  expect((await post(sign('wrong-secret'))).status).toBe(401)

  await page.goto(`/w/${world.workspace.id}/settings?tab=tokens`)
  await page.getByRole('button', { name: 'New token' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('feed reader')
  await page.getByRole('button', { name: 'Create token' }).click()
  const token = (await page.getByRole('dialog').getByLabel('API token').textContent())!
  expect(token).toMatch(/^bk_/)
  await page.getByRole('button', { name: 'Done' }).click()

  const read = await fetch(`${baseURL}/api/v1/feeds/${feedId}/events?after=0`, {
    headers: { Authorization: `Bearer ${token}` },
  })
  expect(read.status).toBe(200)
  const events = (await read.json()) as { items: { body: string; provider_event_id: string }[] }
  expect(events.items).toHaveLength(1)
  expect(events.items[0]?.body).toBe(body)
  expect(events.items[0]?.provider_event_id).toBe(delivery)

  await page.goto(`${project}/feeds/${feedId}`)
  const table = page.getByRole('table', { name: 'Events' })
  await expect(table.getByRole('row', { name: new RegExp(delivery) })).toBeVisible()
  await table.getByRole('row', { name: new RegExp(delivery) }).getByRole('button').click()
  const panel = page.getByRole('complementary', { name: 'Event details' })
  await expect(panel.getByLabel('Body')).toContainText('"ref": "refs/heads/main"')
  await expect(panel.getByLabel('Headers')).toContainText('x-github-event: push')
  await expectCleanPage(page, errors)
})

test('a feed can be renamed, disabled and deleted', async ({ page, world }) => {
  const list = `/w/${world.workspace.id}/p/${world.project.id}/feeds`
  await page.goto(`${list}?new=1`)
  const dialog = page.getByRole('dialog', { name: 'New feed' })
  await dialog.getByLabel('name', { exact: true }).fill('Short lived')
  await dialog.getByLabel('Verifier').selectOption('none')
  await dialog.getByRole('button', { name: 'Create feed' }).click()
  await expect(page.getByRole('heading', { name: 'Short lived' })).toBeVisible()

  await page.getByRole('tab', { name: 'Settings' }).click()
  await page.getByLabel('name', { exact: true }).fill('Renamed')
  await page.getByRole('switch', { name: 'Enabled' }).click()
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('heading', { name: 'Renamed' })).toBeVisible()
  await page.goto(list)
  await expect(page.getByRole('row', { name: /Renamed.*None.*Disabled/ })).toBeVisible()

  await page.getByRole('link', { name: 'Renamed' }).click()
  await page.getByRole('tab', { name: 'Settings' }).click()
  await page.getByRole('button', { name: 'Delete feed' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete feed' }).click()
  await expect(page.getByRole('heading', { name: 'No feeds yet' })).toBeVisible()
})
