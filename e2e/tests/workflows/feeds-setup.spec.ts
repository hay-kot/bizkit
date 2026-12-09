import { randomUUID } from 'node:crypto'

import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { putSecret } from '../../fixtures/scripts'
import { standardWebhooksHeaders } from '../../fixtures/signing'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const ingestOf = (shown: string, baseURL: string) => `${baseURL}/in/${shown.split('/in/')[1]}`

test('rotating the key makes the old URL answer 404 and the new one take deliveries', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const feed = await createFeed(page.request, world, { name: 'Rotating' })
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=setup`)
  await expect(page.getByText('The key has not been rotated')).toBeVisible()
  const before = ingestOf((await page.getByLabel('Ingest URL').textContent())!, baseURL!)
  expect((await fetch(before, { method: 'POST', body: '{}' })).status).toBe(200)

  await page.getByRole('button', { name: 'Rotate key' }).click()
  const confirm = page.getByRole('dialog')
  await expect(confirm).toContainText('stops working')
  await confirm.getByRole('button', { name: 'Rotate key' }).click()
  await expect(page.getByText(/The key was last rotated/)).toBeVisible()

  const after = ingestOf((await page.getByLabel('Ingest URL').textContent())!, baseURL!)
  expect(after).not.toBe(before)
  expect((await fetch(before, { method: 'POST', body: '{}' })).status).toBe(404)
  expect((await fetch(after, { method: 'POST', body: '{}' })).status).toBe(200)
  await expectCleanPage(page, errors)
})

test('the verifier can be changed on the Setup tab', async ({ page, world }) => {
  const errors = trackPageErrors(page)
  const feed = await createFeed(page.request, world, { name: 'Changing' })
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=setup`)
  await expect(page.getByRole('definition').filter({ hasText: 'Deliveries are not verified' })).toBeVisible()

  await page.getByRole('button', { name: 'Change verifier' }).click()
  await page.getByLabel('Verifier').selectOption({ label: 'Slack' })
  await expect(page.getByRole('button', { name: 'Save verifier' })).toBeDisabled()
  await page.getByLabel('Secret 1', { exact: true }).fill('SLACK_SIGNING_SECRET')
  await expectCleanPage(page, errors)
  await page.getByRole('button', { name: 'Save verifier' }).click()

  await expect(page.getByRole('definition').filter({ hasText: 'X-Slack-Signature header' })).toBeVisible()
  await expect(page.getByText('SLACK_SIGNING_SECRET', { exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Change verifier' })).toBeVisible()
  await expectCleanPage(page, errors)
})

test('a Standard Webhooks delivery lands, and the test box accepts a good request and says why it refuses a bad one', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const secret = `whsec_${Buffer.from('feeds-e2e-signing-key-32-bytes!!').toString('base64')}`
  await putSecret(page.request, world, 'SW_SECRET', secret)
  const feed = await createFeed(page.request, world, {
    name: 'Svix',
    verifier: { preset: 'standard_webhooks', secrets: ['SW_SECRET'] },
  })
  const body = JSON.stringify({ type: 'invoice.paid', data: { id: 7 } })
  const id = `msg_${randomUUID()}`
  const signed = standardWebhooksHeaders(secret, body, id)

  const delivery = await fetch(ingestOf(feed.ingest_url, baseURL!), {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...signed },
    body,
  })
  expect(delivery.status).toBe(200)
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}`)
  await expect(page.getByRole('table', { name: 'Events' }).getByRole('row', { name: new RegExp(id) })).toBeVisible()

  await page.getByRole('tab', { name: 'Setup' }).click()
  const lines = Object.entries(signed).map(([name, value]) => `${name}: ${value}`)
  await page.getByLabel('headers, one per line').fill(lines.join('\n'))
  await page.getByLabel('body', { exact: true }).fill(body)
  await page.getByRole('button', { name: 'Run test' }).click()
  await expect(page.getByRole('status', { name: 'Test result' })).toContainText('Accepted, verified by hmac_template:SW_SECRET')
  await expectCleanPage(page, errors)

  await page.getByLabel('body', { exact: true }).fill(body.replace('7', '8'))
  await page.getByRole('button', { name: 'Run test' }).click()
  await expect(page.getByRole('status', { name: 'Test result' })).toContainText('Refused: ')
  await page.getByLabel('headers, one per line').fill('not a header')
  await page.getByRole('button', { name: 'Run test' }).click()
  await expect(page.getByRole('alert')).toContainText('Line 1 is not "Name: value"')
  await expectCleanPage(page, errors)
})

test('a feed with a script verifier refuses until the script exists, then accepts and rejects as the script says', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  await putSecret(page.request, world, 'FEED_TOKEN', 'let-me-in')
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  await page.goto(`${base}/feeds?new=1`)
  const dialog = page.getByRole('dialog', { name: 'New feed' })
  await dialog.getByLabel('name', { exact: true }).fill('Scripted')
  await dialog.getByLabel('Verifier').selectOption({ label: 'Script' })
  await expect(dialog.getByText(/Create it on the Scripts tab/)).toBeVisible()
  await expect(dialog.getByLabel('Secret 1', { exact: true })).toHaveCount(0)
  await dialog.getByRole('button', { name: 'Create feed' }).click()
  await expect(page.getByRole('heading', { name: 'Scripted' })).toBeVisible()

  await page.getByRole('tab', { name: 'Setup' }).click()
  const ingest = ingestOf((await page.getByLabel('Ingest URL').textContent())!, baseURL!)
  const post = (token?: string) =>
    fetch(ingest, { method: 'POST', headers: token ? { 'x-webhook-token': token } : {}, body: '{}' })
  expect((await post('let-me-in')).status).toBe(503)

  await page.getByRole('tab', { name: 'Scripts' }).click()
  await page.getByRole('article', { name: 'feeds.verify' }).getByRole('link', { name: 'Add script' }).click()
  await page.getByLabel('Template').selectOption({ label: 'Check a shared token header' })
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()

  expect((await post('let-me-in')).status).toBe(200)
  expect((await post('wrong')).status).toBe(401)
  expect((await post()).status).toBe(401)

  await page.goto(`${base}/feeds/${page.url().split('/feeds/')[1]!.split('/')[0]}?tab=rejections`)
  await expect(page.getByRole('table', { name: 'Rejections' }).getByRole('row')).toHaveCount(4)
  await expect(page.getByRole('cell', { name: /token does not match/ })).toHaveCount(2)
  await expectCleanPage(page, errors)
})
