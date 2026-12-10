import { createHmac, randomUUID } from 'node:crypto'

import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { putSecret } from '../../fixtures/scripts'
import { githubSignature, stripeSignature } from '../../fixtures/signing'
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
  await expect(dialog.getByLabel('Secret 1', { exact: true })).toHaveValue(SECRET)
  await dialog.getByRole('button', { name: 'Create feed' }).click()
  await expect(page.getByRole('heading', { name: 'Repo events' })).toBeVisible()
  const feedId = page.url().split('/').pop()!

  await page.getByRole('tab', { name: 'Setup' }).click()
  const shown = await page.getByLabel('Ingest URL').textContent()
  expect(shown).toContain('/in/')
  await expect(page.getByText(/GitHub sends X-Hub-Signature-256/)).toBeVisible()
  await expect(page.getByText(SECRET, { exact: true })).toBeVisible()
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
  await table.getByRole('row', { name: new RegExp(delivery) }).getByRole('button').first().click()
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

test('a Stripe feed made with a secret that does not exist yet takes signed deliveries and refuses the rest', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const secret = 'whsec_stripe_e2e'
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds?new=1`)
  const dialog = page.getByRole('dialog', { name: 'New feed' })
  await dialog.getByLabel('name', { exact: true }).fill('Payments')
  await dialog.getByLabel('Verifier').selectOption({ label: 'Stripe' })
  await expect(dialog.getByText(/Stripe sends Stripe-Signature/)).toBeVisible()
  await dialog.getByLabel('Secret 1', { exact: true }).fill('1bad')
  await expect(dialog.getByRole('alert').first()).toContainText('not a valid secret name')
  await expect(dialog.getByRole('button', { name: 'Create feed' })).toBeDisabled()
  await dialog.getByLabel('Secret 1', { exact: true }).fill('STRIPE_WEBHOOK_SECRET')
  await dialog.getByRole('button', { name: 'Add another secret' }).click()
  await dialog.getByLabel('Secret 2', { exact: true }).fill('STRIPE_OLD_SECRET')
  await expectCleanPage(page, errors)
  await dialog.getByRole('button', { name: 'Remove secret 2' }).click()
  await dialog.getByRole('button', { name: 'Create feed' }).click()
  await expect(page.getByRole('heading', { name: 'Payments' })).toBeVisible()
  await putSecret(page.request, world, 'STRIPE_WEBHOOK_SECRET', secret)

  await page.getByRole('tab', { name: 'Setup' }).click()
  const shown = (await page.getByLabel('Ingest URL').textContent())!
  const ingest = `${baseURL}/in/${shown.split('/in/')[1]}`
  const body = JSON.stringify({ id: 'evt_1', type: 'invoice.paid' })
  const post = (signature: string) =>
    fetch(ingest, { method: 'POST', headers: { 'content-type': 'application/json', 'stripe-signature': signature }, body })
  expect((await post(stripeSignature(secret, body))).status).toBe(200)
  expect((await post(stripeSignature('whsec_other', body))).status).toBe(401)

  await page.getByRole('tab', { name: 'Events' }).click()
  const row = page.getByRole('table', { name: 'Events' }).getByRole('row', { name: /evt_1/ })
  await expect(row).toBeVisible()
  await row.getByRole('button').first().click()
  await expect(page.getByRole('complementary', { name: 'Event details' })).toContainText('hmac_template:STRIPE_WEBHOOK_SECRET')
  await expectCleanPage(page, errors)
})

test('a delivery with no signature or a wrong one shows on the Rejections tab with its headers', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  await putSecret(page.request, world, 'GITHUB_WEBHOOK_SECRET', SECRET_VALUE)
  const feed = await createFeed(page.request, world, { name: 'Guarded', githubSecret: 'GITHUB_WEBHOOK_SECRET' })
  const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
  const body = JSON.stringify({ zen: 'Keep it logically awesome.' })

  const unsigned = await fetch(ingest, { method: 'POST', headers: { 'x-e2e-marker': 'unsigned' }, body })
  expect(unsigned.status).toBe(401)
  const wrong = await fetch(ingest, {
    method: 'POST',
    headers: { 'x-e2e-marker': 'wrong', 'x-hub-signature-256': githubSignature('not-the-secret', body) },
    body,
  })
  expect(wrong.status).toBe(401)

  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}`)
  await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
  await page.getByRole('tab', { name: 'Rejections' }).click()
  const table = page.getByRole('table', { name: 'Rejections' })
  await expect(table.getByRole('row')).toHaveCount(3)

  await table.getByRole('row').nth(1).getByRole('button').click()
  const panel = page.getByRole('complementary', { name: 'Rejection details' })
  await expect(panel.getByLabel('Headers')).toContainText('x-e2e-marker: wrong')
  await expect(panel).not.toContainText('Keep it logically awesome')
  await expectCleanPage(page, errors)
})

test('new events appear on the open Events tab without a reload', async ({ page, world, baseURL }) => {
  const errors = trackPageErrors(page)
  const feed = await createFeed(page.request, world, { name: 'Live' })
  const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}`)
  await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
  await expect(page.getByText('Live: new events appear here')).toBeVisible()

  const post = (note: string) =>
    fetch(ingest, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ note }) })
  expect((await post('first')).status).toBe(200)
  const rows = page.getByRole('table', { name: 'Events' }).getByRole('row')
  await expect(rows).toHaveCount(2)
  expect((await post('second')).status).toBe(200)
  await expect(rows).toHaveCount(3)

  await rows.nth(2).getByRole('button').click()
  await expect(page.getByRole('complementary', { name: 'Event details' }).getByLabel('Body')).toContainText('second')
  await expectCleanPage(page, errors)
})
