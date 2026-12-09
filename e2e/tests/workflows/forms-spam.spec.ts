import { expect, test } from '../../fixtures/test'
import { createForm, postJson, postSubmission, solveChallenge } from '../../fixtures/forms'
import { readFile } from 'node:fs/promises'

test.use({ persona: 'team' })

test('a visitor gets field errors, and a valid post lands in the inbox', async ({ page, world, baseURL, namespace }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  await page.goto(`${base}/forms?new=1`)
  await page.getByRole('dialog', { name: 'New form' }).getByLabel('name', { exact: true }).fill('Typed')
  await page.getByRole('button', { name: 'Create form' }).click()
  await expect(page.getByRole('heading', { name: 'Typed', level: 1 })).toBeVisible()

  await page.getByRole('tab', { name: 'Fields' }).click()
  await expect(page.getByText('No fields yet')).toBeVisible()
  await page.getByRole('button', { name: 'Add field' }).click()
  const first = page.getByRole('group', { name: 'Field 1' })
  await first.getByLabel('name', { exact: true }).fill('message')
  await first.getByLabel('max length').fill('20')
  await page.getByRole('button', { name: 'Add field' }).click()
  const second = page.getByRole('group', { name: 'Field 2' })
  await second.getByLabel('name', { exact: true }).fill('email')
  await second.getByLabel('Type of field 2').selectOption('email')
  await second.getByRole('switch', { name: 'Required' }).click()

  await page.getByRole('button', { name: 'Move field 2 up' }).click()
  await expect(first.getByLabel('name', { exact: true })).toHaveValue('email')
  await expect(page.getByRole('button', { name: 'Move field 1 down' })).toBeFocused()

  await page.getByRole('button', { name: 'Add field' }).click()
  await page.getByRole('group', { name: 'Field 3' }).getByLabel('name', { exact: true }).fill('_hidden')
  await page.getByRole('button', { name: 'Save fields' }).click()
  await expect(page.getByRole('group', { name: 'Field 3' }).locator('.error')).toBeVisible()
  await expect(page.getByRole('alert')).toBeVisible()
  await page.getByRole('button', { name: 'Remove field 3' }).click()
  await page.getByRole('button', { name: 'Save fields' }).click()
  await expect(page.getByRole('button', { name: 'Save fields' })).toBeDisabled()

  await page.getByRole('tab', { name: 'Embed' }).click()
  const key = (await page.getByLabel('Endpoint').innerText()).split('/').pop()!
  const bad = await postJson(baseURL!, key, { email: 'nope', message: 'x'.repeat(30) })
  expect(bad.status).toBe(422)
  expect(bad.body['ok']).toBe(false)
  expect(Object.keys(bad.body['errors'] as object).sort()).toEqual(['email', 'message'])

  const html = await fetch(`${baseURL}/f/${key}`, {
    method: 'POST',
    headers: { 'content-type': 'application/x-www-form-urlencoded', accept: 'text/html' },
    body: new URLSearchParams({ email: 'nope', message: 'hi' }),
  })
  expect(html.status).toBe(422)
  expect(html.headers.get('content-type')).toContain('text/html')

  const message = `Fits fine ${namespace}`.slice(0, 20)
  const good = await postJson(baseURL!, key, { email: `ada-${namespace}@bizkit.test`, message })
  expect(good.status).toBe(201)

  await page.getByRole('tab', { name: 'Submissions' }).click()
  await expect(page.getByRole('tab', { name: 'Inbox (1)' })).toBeVisible()
  await expect(page.getByRole('row', { name: new RegExp(`ada-${namespace}`) })).toBeVisible()

  await page.getByRole('tab', { name: 'Embed' }).click()
  const snippet = await page.getByLabel('HTML snippet').innerText()
  expect(snippet).toContain('<input type="email" name="email" required>')
  expect(snippet).toContain('name="message" maxlength="20"')
})

test('the spam folder holds flagged posts: move one to the inbox, delete another', async ({ page, world, baseURL, namespace }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Folders' })
  await postSubmission(baseURL!, form.public_key, { message: `keep ${namespace}`, _gotcha: 'x' })
  await postSubmission(baseURL!, form.public_key, { message: `drop ${namespace}`, _gotcha: 'x' })

  await page.goto(`${base}/forms`)
  const listed = page.getByRole('row', { name: /Folders/ })
  await expect(listed.getByRole('cell').nth(2)).toHaveText('0')
  await expect(listed.getByRole('cell').nth(3)).toHaveText('2')

  await page.goto(`${base}/forms/${form.id}`)
  await expect(page.getByRole('tab', { name: 'Inbox (0)' })).toBeVisible()
  await page.getByRole('tab', { name: 'Spam (2)' }).click()
  const keep = page.getByRole('row', { name: new RegExp(`keep ${namespace}`) })
  await expect(keep.getByText('honeypot')).toBeVisible()
  await keep.getByRole('button').click()
  await page.getByRole('complementary', { name: 'Submission details' }).getByRole('button', { name: 'Not spam' }).click()
  await expect(keep).toBeHidden()
  await expect(page.getByRole('tab', { name: 'Inbox (1)' })).toBeVisible()
  await expect(page.getByRole('tab', { name: 'Spam (1)' })).toBeVisible()

  await page.getByRole('tab', { name: /^Inbox/ }).click()
  await expect(page.getByRole('row', { name: new RegExp(`keep ${namespace}`) })).toBeVisible()

  await page.getByRole('tab', { name: /^Spam/ }).click()
  await page.getByRole('row', { name: new RegExp(`drop ${namespace}`) }).getByRole('button').click()
  await page.getByRole('complementary', { name: 'Submission details' }).getByRole('button', { name: 'Delete' }).click()
  await page.getByRole('dialog', { name: 'Delete submission' }).getByRole('button', { name: 'Delete submission' }).click()
  await expect(page.getByRole('tab', { name: 'Spam (0)' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'No spam' })).toBeVisible()

  await page.goto(`${base}/forms`)
  await expect(page.getByRole('row', { name: /Folders/ }).getByRole('cell').nth(2)).toHaveText('1')
  await expect(page.getByRole('row', { name: /Folders/ }).getByRole('cell').nth(3)).toHaveText('0')
})

test('Export CSV downloads the current folder', async ({ page, world, baseURL, namespace }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Exports' })
  await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: `hello ${namespace}` })
  await postSubmission(baseURL!, form.public_key, { name: 'Bot', message: 'spammy', _gotcha: 'x' })

  await page.goto(`${base}/forms/${form.id}`)
  await expect(page.getByRole('row', { name: new RegExp(`hello ${namespace}`) })).toBeVisible()
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('link', { name: 'Export CSV' }).click()])
  expect(download.suggestedFilename()).toMatch(/\.csv$/)
  const lines = (await readFile((await download.path())!, 'utf8')).trim().split(/\r?\n/)
  expect(lines[0]).toBe('id,created_at,status,message,name')
  expect(lines).toHaveLength(2)
  expect(lines[1]).toMatch(new RegExp(`,inbox,hello ${namespace},Ada$`))
})

test('challenge mode: a solved proof lands in the inbox, a missing one is spam', async ({ page, world, baseURL, namespace }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Proof' })
  await page.goto(`${base}/forms/${form.id}?tab=settings`)
  await page.getByRole('radio', { name: /Challenge/ }).check()
  await page.getByLabel('minimum fill time (seconds)').fill('0')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeDisabled()

  await page.getByRole('tab', { name: 'Embed' }).click()
  const snippet = await page.getByLabel('HTML snippet').innerText()
  expect(snippet).toContain(`<altcha-widget challengeurl="${baseURL}/f/${form.public_key}/challenge">`)
  expect(snippet).toContain('altcha.min.js')

  const altcha = await solveChallenge(baseURL!, form.public_key)
  const solved = await postJson(baseURL!, form.public_key, { message: `solved ${namespace}`, altcha })
  expect(solved.status).toBe(201)
  const bare = await postJson(baseURL!, form.public_key, { message: `bare ${namespace}` })
  expect(bare.status).toBe(201)

  await page.getByRole('tab', { name: 'Submissions' }).click()
  await expect(page.getByRole('row', { name: new RegExp(`solved ${namespace}`) })).toBeVisible()
  await expect(page.getByRole('tab', { name: 'Inbox (1)' })).toBeVisible()
  await page.getByRole('tab', { name: 'Spam (1)' }).click()
  await expect(page.getByRole('row', { name: new RegExp(`bare ${namespace}`) })).toBeVisible()
})
