import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { createForm } from '../../fixtures/forms'
import { blockEditorChunk, createScript, expectSource, fillSource, putSecret, sinkRequests, sourceBox } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const ACCEPT = 'export default function (input, ctx) {\n  ctx.log("checking")\n  return { action: "accept" }\n}\n'

test('a pre_validate case passes, fails when its expectation changes, and saves with the script', async ({
  page,
  world,
}) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Guarded' })
  await createScript(page.request, world, {
    owner: { kind: 'forms.form', id: form.id },
    hook: 'forms.pre_validate',
    name: 'Check',
    source: ACCEPT,
  })

  await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
  await sourceBox(page)
  const tests = page.getByRole('region', { name: 'Tests' })
  await expect(tests.getByRole('heading', { name: 'No test cases' })).toBeVisible()
  await expect(tests.getByRole('button', { name: 'Run tests' })).toBeDisabled()

  await tests.getByRole('button', { name: 'Add test case' }).click()
  await tests.getByLabel('case name').fill('accepts a plain post')
  await expect(tests.getByLabel('input (JSON)')).toHaveValue(/"form"/)
  await tests.getByLabel('Expect', { exact: true }).selectOption({ label: 'Output equals' })
  await tests.getByLabel('expected output (JSON)').fill('{ "action": "accept" }')
  await tests.getByLabel('logs contain').fill('checking')

  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(save).toBeEnabled()
  await tests.getByRole('button', { name: 'Run tests' }).click()
  const list = tests.getByRole('list', { name: 'Test cases' })
  await expect(list.getByText('Pass')).toBeVisible()
  const result = tests.getByRole('region', { name: 'Result of accepts a plain post' })
  await expect(result.getByLabel('Logs')).toHaveText('checking')
  await expect(result.getByLabel('Output')).toContainText('"action": "accept"')
  await expectCleanPage(page, errors)

  // A rename keeps the case's result until the next run.
  await tests.getByLabel('case name').fill('renamed case')
  await expect(list.getByRole('button', { name: 'renamed case' })).toBeVisible()
  await expect(list.getByText('Pass')).toBeVisible()
  await expect(result).toBeVisible()
  await tests.getByLabel('case name').fill('accepts a plain post')

  await tests.getByLabel('expected output (JSON)').fill('{ "action": "spam", "reason": "x" }')
  await tests.getByRole('button', { name: 'Run tests' }).click()
  await expect(list.getByText('Fail')).toBeVisible()
  await expect(result.getByLabel('Reason')).toContainText('expected the output')
  await expectCleanPage(page, errors)

  // The editor's unsaved source is what runs, so a new return value turns the case back to pass.
  await fillSource(page, 'export default function (input, ctx) {\n  ctx.log("checking")\n  return { action: "spam", reason: "x" }\n}\n')
  await tests.getByRole('button', { name: 'Run tests' }).click()
  await expect(list.getByText('Pass')).toBeVisible()

  await save.click()
  await expect(save).toBeDisabled()
  await page.reload()
  await sourceBox(page)
  await page.getByRole('button', { name: 'accepts a plain post' }).click()
  await expect(tests.getByLabel('expected output (JSON)')).toHaveValue(/"spam"/)
  await expectCleanPage(page, errors)

  await tests.getByRole('button', { name: 'Delete case' }).click()
  await expect(tests.getByRole('heading', { name: 'No test cases' })).toBeVisible()
  await expect(save).toBeEnabled()
  await save.click()
  await expect(save).toBeDisabled()
  await page.reload()
  await expect(tests.getByRole('heading', { name: 'No test cases' })).toBeVisible()
})

test('a feed case with ctx.fetch shows the recorded call and sends nothing', async ({
  page,
  world,
  namespace,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const url = `${baseURL}/__test/sink/${namespace}`
  await putSecret(page.request, world, 'DISCORD_WEBHOOK_URL', url)
  const feed = await createFeed(page.request, world, { name: 'Repo events' })
  await createScript(page.request, world, {
    owner: { kind: 'feeds.feed', id: feed.id },
    hook: 'feeds.event_received',
    name: 'Notify',
    source:
      'export default async function (input, ctx) {\n' +
      '  const res = await ctx.fetch(ctx.secrets.DISCORD_WEBHOOK_URL, { method: "POST", body: JSON.stringify({ hi: 1 }) })\n' +
      '  ctx.log("status " + res.status)\n}\n',
  })

  await page.goto(`${base}/feeds/${feed.id}/scripts/feeds.event_received`)
  await sourceBox(page)
  const tests = page.getByRole('region', { name: 'Tests' })
  await tests.getByRole('button', { name: 'Add test case' }).click()
  await tests.getByLabel('case name').fill('posts to the hook')
  await tests.getByLabel('test secrets (JSON)').fill(`{ "DISCORD_WEBHOOK_URL": "${url}" }`)
  await tests.getByLabel('fetch status').fill('202')
  await tests.getByLabel('logs contain').fill('status 202')
  await tests.getByRole('button', { name: 'Run tests' }).click()

  await expect(tests.getByRole('list', { name: 'Test cases' }).getByText('Pass')).toBeVisible()
  const call = tests.getByLabel('Fetch call 1')
  await expect(call).toContainText(`POST ${url}`)
  await expect(call).toContainText('{"hi":1}')
  await expectCleanPage(page, errors)
  expect(await sinkRequests(baseURL!, namespace), 'the sink saw nothing').toEqual([])

  // Without a test value the secret reads as a placeholder, which is not a URL: the case errors.
  await tests.getByLabel('test secrets (JSON)').fill('')
  await tests.getByRole('button', { name: 'Run tests' }).click()
  await expect(tests.getByRole('list', { name: 'Test cases' }).getByText('Error')).toBeVisible()
  await expect(tests.getByLabel('Error', { exact: true })).toContainText('absolute http')
  expect(await sinkRequests(baseURL!, namespace)).toEqual([])
})

test('a new script takes test cases before its first save, runs them and saves them with it', async ({
  page,
  world,
}) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Fresh' })

  await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
  await sourceBox(page)
  const tests = page.getByRole('region', { name: 'Tests' })
  await expect(page.getByRole('button', { name: 'Delete script' })).toHaveCount(0)
  await fillSource(page, ACCEPT)
  await tests.getByRole('button', { name: 'Add test case' }).click()
  await tests.getByLabel('case name').fill('accepts a plain post')
  await tests.getByLabel('Expect', { exact: true }).selectOption({ label: 'Output equals' })
  await tests.getByLabel('expected output (JSON)').fill('{ "action": "accept" }')
  await tests.getByRole('button', { name: 'Run tests' }).click()
  await expect(tests.getByRole('list', { name: 'Test cases' }).getByText('Pass')).toBeVisible()
  await expectCleanPage(page, errors)

  // The cases call fails after the script is created: the script stays, the draft stays, the error shows.
  const putUrl = /\/scripts\/[^/]+\/tests$/
  await page.route(putUrl, (route) =>
    route.request().method() === 'PUT' ? route.abort() : route.continue(),
  )
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('alert').filter({ hasText: 'test cases were not saved' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()
  await expect(tests.getByRole('button', { name: 'accepts a plain post' })).toBeVisible()
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(save).toBeEnabled()

  await page.unroute(putUrl)
  await save.click()
  await expect(save).toBeDisabled()
  await page.reload()
  await expectSource(page, ACCEPT)
  await expect(tests.getByRole('button', { name: 'accepts a plain post' })).toBeVisible()
  await expectCleanPage(page, errors)
})

test('the plain textarea stays and saves when the editor chunk fails to load', async ({ page, world }) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Plain' })
  await createScript(page.request, world, {
    owner: { kind: 'forms.form', id: form.id },
    hook: 'forms.pre_validate',
    name: 'Check',
    source: ACCEPT,
  })
  const allowChunk = await blockEditorChunk(page)

  await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
  const box = page.getByLabel('Source', { exact: true })
  await expect(box).toBeVisible()
  await expect(box).toHaveValue(ACCEPT)
  await expect(page.locator('.code-editor[data-ready]')).toHaveCount(0)
  const typed = 'export default function (input, ctx) {\n  ctx.log("plain")\n}\n'
  await box.fill(typed)
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(save).toBeEnabled()
  await expectCleanPage(page, errors)
  await save.click()
  await expect(save).toBeDisabled()

  await allowChunk()
  await page.reload()
  await expectSource(page, typed)
  await expectCleanPage(page, errors)
})
