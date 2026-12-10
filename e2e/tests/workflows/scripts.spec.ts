import { createHmac, randomUUID } from 'node:crypto'

import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { createForm, postJson, postSubmission } from '../../fixtures/forms'
import { createScript, expectSource, fillSource, listScripts, putSecret, readSource, sinkRequests } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const refreshUntilRun = async (page: import('@playwright/test').Page, cause: RegExp) => {
  const runs = page.getByRole('table', { name: 'Runs' })
  await expect(async () => {
    await page.getByRole('button', { name: 'Refresh runs' }).click()
    await expect(runs.getByRole('row', { name: cause }).first()).toBeVisible({ timeout: 1000 })
  }).toPass()
  return runs
}

test('a Discord script on a form posts a submission to the sink and its run hides the secret', async ({
  page,
  world,
  namespace,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const url = `${baseURL}/__test/sink/${namespace}`
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  await putSecret(page.request, world, 'DISCORD_WEBHOOK_URL', url)
  const form = await createForm(page.request, world, { name: 'Contact' })

  await page.goto(`${base}/forms/${form.id}`)
  await page.getByRole('tab', { name: 'Scripts' }).click()
  const card = page.getByRole('article', { name: 'forms.submission_created' })
  await expect(card.getByText('No script')).toBeVisible()
  await card.getByRole('link', { name: 'Add script' }).click()
  await expect(page).toHaveURL(`${base}/forms/${form.id}/scripts/forms.submission_created`)
  await expect(page.getByRole('heading', { name: 'Contact', level: 1 })).toBeVisible()
  await page.getByLabel('Template').selectOption({ label: 'Notify on Discord' })
  await expectSource(page, /ctx\.secrets\.DISCORD_WEBHOOK_URL/)
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()

  // Log the secret too, so the run shows that the server hides it.
  const edited = (await readSource(page)).replace('  const text', '  ctx.log("posting to", url);\n  const text')
  await fillSource(page, edited)
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await save.click()
  await expect(save).toBeDisabled()

  await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: `hello ${namespace}` })
  await expect
    .poll(async () => (await sinkRequests(baseURL!, namespace)).length, { message: 'the sink gets a post' })
    .toBe(1)
  const [received] = await sinkRequests(baseURL!, namespace)
  expect(received?.method).toBe('POST')
  const body = JSON.parse(received!.body) as { content: string }
  expect(body.content).toContain(`hello ${namespace}`)
  expect(body.content).toContain('New submission on Contact')

  const runs = await refreshUntilRun(page, /Event.*ok/)
  await runs.getByRole('row', { name: /Event.*ok/ }).getByRole('button').click()
  const panel = page.getByRole('complementary', { name: 'Run details' })
  await expect(panel.getByText('ok', { exact: true })).toBeVisible()
  await expect(panel.getByLabel('Logs')).toContainText('[secret:DISCORD_WEBHOOK_URL]')
  await expect(panel).not.toContainText(url)
  await expect(panel).not.toContainText(namespace)
  await expectCleanPage(page, errors)
})

test("a feed's event_received script posts to the sink after a signed delivery", async ({
  page,
  world,
  namespace,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const url = `${baseURL}/__test/sink/${namespace}`
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const secret = 'whsec-feed-script-e2e'
  await putSecret(page.request, world, 'DISCORD_WEBHOOK_URL', url)
  await putSecret(page.request, world, 'GITHUB_WEBHOOK_SECRET', secret)
  const feed = await createFeed(page.request, world, { name: 'Repo events', githubSecret: 'GITHUB_WEBHOOK_SECRET' })

  await page.goto(`${base}/feeds/${feed.id}`)
  await page.getByRole('tab', { name: 'Scripts' }).click()
  await expect(page.getByRole('article', { name: 'feeds.verify' })).toBeVisible()
  await page.getByRole('article', { name: 'feeds.event_received' }).getByRole('link', { name: 'Add script' }).click()
  await expect(page).toHaveURL(`${base}/feeds/${feed.id}/scripts/feeds.event_received`)
  await page.getByLabel('Template').selectOption({ label: 'Notify on Discord' })
  await expectSource(page, /event\.body/)
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()

  const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
  const body = JSON.stringify({ ref: 'refs/heads/main', note: namespace })
  const signature = `sha256=${createHmac('sha256', secret).update(body).digest('hex')}`
  const delivery = await fetch(ingest, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      'x-github-event': 'push',
      'x-github-delivery': randomUUID(),
      'x-hub-signature-256': signature,
    },
    body,
  })
  expect(delivery.status).toBe(200)

  await expect
    .poll(async () => (await sinkRequests(baseURL!, namespace)).length, { message: 'the sink gets a post' })
    .toBe(1)
  const [received] = await sinkRequests(baseURL!, namespace)
  const posted = JSON.parse(received!.body) as { content: string }
  expect(posted.content).toContain('New event on Repo events')
  expect(posted.content).toContain(namespace)

  await refreshUntilRun(page, /Event.*ok/)
  await expectCleanPage(page, errors)
})

test('a pre_validate script from the template rejects a submission and the run shows', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Guarded' })

  await page.goto(`${base}/forms/${form.id}`)
  await page.getByRole('tab', { name: 'Scripts' }).click()
  await page.getByRole('article', { name: 'forms.pre_validate' }).getByRole('link', { name: 'Add script' }).click()
  await page.getByLabel('Template').selectOption({ label: 'Block words and links' })
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()

  const rejected = await postJson(baseURL!, form.public_key, { message: 'Win at the casino today' })
  expect(rejected.status).toBe(422)
  expect(JSON.stringify(rejected.body)).toContain('casino')
  const accepted = await postJson(baseURL!, form.public_key, { message: 'Please call me back' })
  expect(accepted.status).toBeLessThan(300)

  const runs = await refreshUntilRun(page, /Request.*ok/)
  await expect(runs.getByRole('row', { name: /Request.*ok/ })).toHaveCount(2)
  await runs.getByRole('row', { name: /Request.*ok/ }).first().getByRole('button').click()
  const panel = page.getByRole('complementary', { name: 'Run details' })
  await expect(panel.getByLabel('Output')).toContainText('"action"')
  await expectCleanPage(page, errors)
})

test('saving a script with a syntax error shows the error and keeps the source', async ({ page, world }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Broken later' })
  await page.goto(`${base}/forms/${form.id}/scripts/forms.submission_created`)
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()

  await fillSource(page, 'export default (')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('alert').filter({ hasText: /^Source / })).toBeVisible()
  await expectSource(page, 'export default (')
  await page.reload()
  await expectSource(page, /export default async function/)
})

test('a new script with a syntax error is refused and nothing is made', async ({ page, world }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Never made' })
  await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
  await fillSource(page, 'export default (')
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('alert').filter({ hasText: /^Source / })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Delete script' })).toHaveCount(0)
  expect(await listScripts(page.request, world, { kind: 'forms.form', id: form.id })).toEqual([])
})

test("a script card shows its newest run from the scripts list, without a runs request per script", async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Counted' })
  const owner = { kind: 'forms.form', id: form.id } as const
  await createScript(page.request, world, { owner, hook: 'forms.submission_created', name: 'Log it' })

  await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: 'hi' })
  await expect
    .poll(async () => {
      const scripts = await listScripts(page.request, world, owner)
      return scripts.find((s) => s.hook === 'forms.submission_created')?.last_run?.status
    }, { message: 'the run is recorded' })
    .toBe('ok')

  const runRequests: string[] = []
  page.on('request', (request) => {
    if (/\/scripts\/[^/]+\/runs/.test(new URL(request.url()).pathname)) runRequests.push(request.url())
  })
  await page.goto(`${base}/forms/${form.id}?tab=scripts.form`)
  const ran = page.getByRole('article', { name: 'forms.submission_created' })
  await expect(ran.getByText('Log it', { exact: true })).toBeVisible()
  await expect(ran.getByText('ok', { exact: true })).toBeVisible()
  await expect(ran.getByText(/^(just now|\d+ minutes? ago)$/)).toBeVisible()
  expect(runRequests).toEqual([])
  await expectCleanPage(page, errors)
})

test('a script can be disabled from its card and deleted from its editor', async ({ page, world }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const feed = await createFeed(page.request, world, { name: 'Short lived' })
  await createScript(page.request, world, {
    owner: { kind: 'feeds.feed', id: feed.id },
    hook: 'feeds.event_received',
    name: 'Forward',
  })

  await page.goto(`${base}/feeds/${feed.id}?tab=scripts.feed`)
  const card = page.getByRole('article', { name: 'feeds.event_received' })
  await expect(card.getByText('Forward', { exact: true })).toBeVisible()
  await expect(card.getByText('No runs yet')).toBeVisible()
  await expect(card.getByText('Disabled', { exact: true })).toBeHidden()
  const enabled = card.getByRole('switch', { name: 'Enabled' })
  await expect(enabled).toHaveAttribute('aria-checked', 'true')
  await enabled.click()
  await expect(enabled).toHaveAttribute('aria-checked', 'false')
  await expect(card.getByText('Disabled', { exact: true })).toBeVisible()
  await page.reload()
  await expect(card.getByRole('switch', { name: 'Enabled' })).toHaveAttribute('aria-checked', 'false')

  await card.getByRole('link', { name: 'Edit' }).click()
  await expect(page).toHaveURL(`${base}/feeds/${feed.id}/scripts/feeds.event_received`)
  await expect(page.getByRole('heading', { name: 'Short lived', level: 1 })).toBeVisible()
  await page.getByRole('button', { name: 'Delete script' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete script' }).click()
  await expect(page).toHaveURL(`${base}/feeds/${feed.id}?tab=scripts.feed`)
  await expect(page.getByRole('article', { name: 'feeds.event_received' }).getByText('No script')).toBeVisible()
})

test('deleting a form deletes its scripts', async ({ page, world }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Doomed' })
  const owner = { kind: 'forms.form', id: form.id } as const
  await createScript(page.request, world, { owner, hook: 'forms.pre_validate', name: 'Check' })
  await createScript(page.request, world, { owner, hook: 'forms.submission_created', name: 'Notify' })
  expect(await listScripts(page.request, world, owner)).toHaveLength(2)

  await page.goto(`${base}/forms/${form.id}`)
  await page.getByRole('tab', { name: 'Settings' }).click()
  await page.getByRole('button', { name: 'Delete form' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete form' }).click()
  await expect(page).toHaveURL(`${base}/forms`)
  expect(await listScripts(page.request, world, owner)).toEqual([])
})

test('the Scripts tab goes away while the module is off', async ({ page, world }) => {
  const form = await createForm(page.request, world, { name: 'Contact' })
  const formPage = `/w/${world.workspace.id}/p/${world.project.id}/forms/${form.id}`
  await page.goto(formPage)
  await expect(page.getByRole('tab', { name: 'Scripts' })).toBeVisible()
  await page.goto(`/w/${world.workspace.id}/settings?tab=features`)
  await page.getByRole('switch', { name: 'scripts' }).click()
  await expect(page.getByRole('switch', { name: 'scripts' })).toHaveAttribute('aria-checked', 'false')
  await page.goto(formPage)
  await expect(page.getByRole('heading', { name: 'Contact', level: 1 })).toBeVisible()
  await expect(page.getByRole('tab', { name: 'Scripts' })).toHaveCount(0)
  await page.goto(`${formPage}/scripts/forms.pre_validate`)
  await expect(page.getByRole('heading', { name: 'This module is turned off in this workspace' })).toBeVisible()
})
