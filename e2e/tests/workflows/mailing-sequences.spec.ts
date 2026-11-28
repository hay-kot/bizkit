import { emailLinkPath } from '../../fixtures/mailpit'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('a new subscriber gets the first step of a sequence, converts and can be taken out', async ({
  page,
  playwright,
  request,
  world,
  namespace,
  baseURL,
}) => {
  const workspace = world.workspaces.main!.id
  const project = `/w/${workspace}/p/${world.projects.site!.id}`
  const headers = { Origin: new URL(baseURL!).origin }
  const created = await page.request.post(`/api/v1/workspaces/${workspace}/mailing/lists`, {
    data: { name: 'Product news', project_id: world.projects.site!.id, double_opt_in: false },
    headers,
  })
  expect(created.status()).toBe(201)
  const list = await created.json()
  const analytics = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${world.api_keys.full!.token}` },
  })
  const analyticsBase = `/api/v1/workspaces/${workspace}/analytics`
  const site = await analytics.post(`${analyticsBase}/site`, { data: { project_id: world.projects.site!.id } })
  expect(site.status()).toBe(201)
  const goal = await analytics.post(`${analyticsBase}/goals`, {
    data: { project_id: world.projects.site!.id, name: 'Signed up', kind: 'event', match: 'signed_up' },
  })
  expect(goal.status()).toBe(201)

  await page.goto(`${project}/mailing/sequences`)
  await page.getByRole('button', { name: 'New sequence' }).first().click()
  await page.getByLabel('Name').fill('Welcome series')
  await page.getByRole('button', { name: 'Create sequence' }).click()
  await expect(page.getByRole('heading', { name: 'Welcome series' })).toBeVisible()

  await page.getByRole('button', { name: 'Add step' }).click()
  const first = page.getByRole('group', { name: 'Step 1' })
  await first.getByLabel('Subject').fill(`Welcome ${namespace}`)
  await first.getByLabel('Body').fill('Hi {{ name }}, thanks for joining. [Read the guide](https://example.com/guide)')
  await page.getByRole('button', { name: 'Add step' }).click()
  const second = page.getByRole('group', { name: 'Step 2' })
  await expect(second.getByLabel('Wait (hours)')).toHaveValue('24')
  await second.getByLabel('Subject').fill('Day one')
  await page.getByText('Enroll new contacts').click()
  await page.getByText('Track opens and clicks').click()
  await page.getByRole('combobox', { name: 'Conversion goal' }).click()
  await page.getByRole('option', { name: 'Signed up' }).click()
  await expect(page.getByLabel('Counts for')).toHaveValue('30')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('button', { name: 'Saved' })).toBeVisible()

  const lea = `lea+${namespace}@e2e.test`
  const added = await page.request.post(`/api/v1/workspaces/${workspace}/mailing/lists/${list.id}/contacts`, {
    data: { email: lea, name: 'Lea' },
    headers,
  })
  expect(added.status()).toBe(201)
  await emailLinkPath(request, lea, /https?:\/\/\S+\/m\/mailing\/public\/unsubscribe\?t=[\w-]+/)

  await page.reload()
  const enrollments = page.getByRole('table', { name: 'Enrollments' })
  const row = enrollments.getByRole('row', { name: new RegExp(lea.replace(/[+.]/g, '\\$&')) })
  await expect(row).toContainText('active')
  await expect(row).toContainText('1 of 2')
  await expect(page.getByRole('table', { name: 'Send log' }).getByRole('row', { name: /sent/ })).toBeVisible({
    timeout: 15_000,
  })

  const pixel = await emailLinkPath(request, lea, /https?:\/\/[^\s"]+\/m\/mailing\/public\/t\/[\w-]+\/open/)
  expect((await page.request.get(pixel)).headers()['content-type']).toBe('image/gif')
  const link = await page.request.get(pixel.replace(/open$/, 'l/0'), { maxRedirects: 0 })
  expect(link.status()).toBe(303)
  expect(link.headers().location).toBe('https://example.com/guide')

  const events = [
    { name: '$identify', user_id: 'lea', traits: { email: lea } },
    { name: 'signed_up', user_id: 'lea' },
  ]
  const sent = await analytics.post(`${analyticsBase}/events`, {
    data: { project_id: world.projects.site!.id, events },
  })
  expect(sent.status()).toBe(200)
  await analytics.dispose()
  const enrollmentsPath = `/api/v1/workspaces/${workspace}/mailing/sequences/${page.url().split('/').pop()}/enrollments?converted=true`
  // The goal reaches mailing through the writer's flush and two jobs.
  await expect
    .poll(async () => ((await (await page.request.get(enrollmentsPath)).json()) as { items: unknown[] }).items.length, {
      timeout: 15_000,
    })
    .toBe(1)

  await page.getByRole('link', { name: 'Overview' }).click()
  await expect(page).toHaveURL(/\/overview/)
  const tile = (label: string) => page.locator('dl > div').filter({ has: page.getByText(label, { exact: true }) })
  await expect(tile('Started')).toContainText('1')
  await expect(tile('Sent')).toContainText('1')
  await expect(tile('Opened')).toContainText('1')
  await expect(tile('Clicked')).toContainText('1')
  await expect(tile('Open rate')).toContainText('100')
  await expect(tile('Converted')).toContainText('1')
  await expect(tile('Conversion rate')).toContainText('100')
  const messages = page.getByRole('region', { name: 'Messages' })
  await messages.getByRole('radio', { name: 'Clicked' }).click()
  await expect(messages.getByRole('listitem').first()).toContainText(`1. Welcome ${namespace}`)
  await messages.getByRole('radio', { name: 'Converted' }).click()
  await expect(messages.getByRole('listitem').first()).toContainText(`1. Welcome ${namespace}`)
  const reach = page.getByRole('region', { name: 'Step reach' })
  await expect(reach.getByRole('listitem').first()).toContainText(`1. Welcome ${namespace}`)
  const waiting = page.getByRole('region', { name: 'In the sequence now' })
  await expect(waiting.getByRole('listitem')).toHaveCount(1)
  await expect(waiting.getByRole('listitem').first()).toContainText('2. Day one')

  await page.getByRole('link', { name: 'View converted people' }).click()
  await expect(page).toHaveURL(/enrollments=converted/)
  await expect(row).toBeVisible()
  await expect(page.getByRole('combobox', { name: 'Show' })).toContainText('Converted')

  await page.getByRole('link', { name: 'Steps' }).click()
  await expect(page.getByRole('button', { name: 'Saved' })).toBeVisible()
  await row.getByRole('button', { name: `Take ${lea} out` }).click()
  await page.getByRole('button', { name: 'Take out' }).click()
  await expect(row).toContainText('exited')
})
