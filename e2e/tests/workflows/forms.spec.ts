import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { sinkRequests } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('a visitor submission reaches Discord, the inbox and the script runs', async ({
  page,
  world,
  namespace,
  baseURL,
  visitor,
}) => {
  const errors = trackPageErrors(page)
  const url = `${baseURL}/__test/sink/${namespace}`
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const message = `Please call me back ${namespace}`

  await page.goto(`${base}/secrets`)
  await page.getByRole('button', { name: 'Set secret' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('DISCORD_WEBHOOK_URL')
  await page.getByRole('dialog').getByLabel('value').fill(url)
  await page.getByRole('button', { name: 'Save secret' }).click()
  await expect(page.getByRole('row', { name: /DISCORD_WEBHOOK_URL/ })).toBeVisible()

  await page.getByRole('link', { name: 'Forms', exact: true }).click()
  await expect(page).toHaveURL(`${base}/forms`)
  await page.getByRole('button', { name: 'New form' }).first().click()
  await page.getByRole('dialog', { name: 'New form' }).getByLabel('name', { exact: true }).fill('Contact us')
  await page.getByRole('button', { name: 'Create form' }).click()
  await expect(page.getByRole('heading', { name: 'Contact us', level: 1 })).toBeVisible()

  await page.getByRole('tab', { name: 'Scripts' }).click()
  await page.getByRole('link', { name: 'Notify on Discord' }).click()
  await expect(page).toHaveURL(/\/forms\/[^/]+\/scripts\/forms\.submission_created\?template=discord$/)
  await expect(page.getByRole('heading', { name: 'Contact us', level: 1 })).toBeVisible()
  await expect(page.getByLabel('name', { exact: true })).toHaveValue('Notify on Discord')
  await expect(page.getByLabel('Source')).toHaveValue(/submission\.data/)
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()
  await page.getByRole('link', { name: /^Back to Contact us scripts/ }).click()
  const card = page.getByRole('article', { name: 'forms.submission_created' })
  await expect(card.getByText('Notify on Discord')).toBeVisible()
  await expect(card.getByRole('switch', { name: 'Enabled' })).toHaveAttribute('aria-checked', 'true')

  await page.getByRole('tab', { name: 'Embed' }).click()
  const snippet = await page.getByLabel('HTML snippet').innerText()
  expect(snippet).toContain('name="_gotcha"')

  const guest = await visitor()
  await guest.setContent(`<!doctype html><title>Site</title>${snippet}`)
  await guest.getByLabel('Name').fill('Ada Lovelace')
  await guest.getByLabel('Email').fill(`ada-${namespace}@bizkit.test`)
  await guest.getByLabel('Message').fill(message)
  await Promise.all([guest.waitForNavigation(), guest.getByRole('button', { name: 'Send' }).click()])
  await expect(guest).toHaveURL(/\/f\//)
  await expect(guest.locator('body')).toContainText(/thank/i)

  await expect
    .poll(async () => (await sinkRequests(baseURL!, namespace)).length, { message: 'the sink gets a post' })
    .toBe(1)
  const [received] = await sinkRequests(baseURL!, namespace)
  const body = JSON.parse(received!.body) as { content: string }
  expect(body.content).toContain('Contact us')
  expect(body.content).toContain(message)

  await page.getByRole('tab', { name: 'Submissions' }).click()
  const row = page.getByRole('row', { name: new RegExp(message) })
  await expect(async () => {
    await page.getByRole('button', { name: 'Refresh submissions' }).click()
    await expect(row).toBeVisible({ timeout: 1000 })
  }).toPass()
  await expect(row.getByText('inbox')).toBeVisible()
  await row.getByRole('button').click()
  const panel = page.getByRole('complementary', { name: 'Submission details' })
  const fields = panel.getByRole('definition')
  await expect(fields.filter({ hasText: message })).toBeVisible()
  await expect(panel).toContainText('Ada Lovelace')
  await expect(panel).toContainText(`ada-${namespace}@bizkit.test`)
  await expect(panel.getByText('user agent')).toBeVisible()

  await page.getByRole('tab', { name: 'Scripts' }).click()
  await page.getByRole('article', { name: 'forms.submission_created' }).getByRole('link', { name: 'Edit' }).click()
  const runs = page.getByRole('table', { name: 'Runs' })
  await expect(async () => {
    await page.getByRole('button', { name: 'Refresh runs' }).click()
    await expect(runs.getByRole('row', { name: /Event.*ok/ })).toBeVisible({ timeout: 1000 })
  }).toPass()
  await expectCleanPage(page, errors)
})

test('a post that fills the honeypot is stored as spam and does not notify', async ({
  page,
  world,
  namespace,
  baseURL,
  visitor,
}) => {
  const url = `${baseURL}/__test/sink/${namespace}`
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  await page.goto(`${base}/secrets`)
  await page.getByRole('button', { name: 'Set secret' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('DISCORD_WEBHOOK_URL')
  await page.getByRole('dialog').getByLabel('value').fill(url)
  await page.getByRole('button', { name: 'Save secret' }).click()
  await expect(page.getByRole('row', { name: /DISCORD_WEBHOOK_URL/ })).toBeVisible()

  await page.goto(`${base}/forms?new=1`)
  await page.getByRole('dialog', { name: 'New form' }).getByLabel('name', { exact: true }).fill('Bot bait')
  await page.getByRole('button', { name: 'Create form' }).click()
  await expect(page.getByRole('heading', { name: 'Bot bait', level: 1 })).toBeVisible()
  await page.getByRole('tab', { name: 'Scripts' }).click()
  await page.getByRole('link', { name: 'Notify on Discord' }).click()
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('button', { name: 'Delete script' })).toBeVisible()
  await page.getByRole('link', { name: /^Back to Bot bait scripts/ }).click()
  await expect(page.getByRole('article', { name: 'forms.submission_created' }).getByText('Notify on Discord')).toBeVisible()

  await page.getByRole('tab', { name: 'Embed' }).click()
  const snippet = await page.getByLabel('HTML snippet').innerText()
  const guest = await visitor()
  await guest.setContent(`<!doctype html>${snippet}`)
  await guest.getByLabel('Name').fill('Robot')
  await guest.getByLabel('Email').fill(`bot-${namespace}@bizkit.test`)
  await guest.getByLabel('Message').fill(`Buy now ${namespace}`)
  await guest.locator('input[name="_gotcha"]').fill('gotcha')
  await Promise.all([guest.waitForNavigation(), guest.getByRole('button', { name: 'Send' }).click()])

  await page.getByRole('tab', { name: 'Submissions' }).click()
  await page.getByRole('tab', { name: /^Spam/ }).click()
  const row = page.getByRole('row', { name: new RegExp(`Buy now ${namespace}`) })
  await expect(async () => {
    await page.getByRole('button', { name: 'Refresh submissions' }).click()
    await expect(row).toBeVisible({ timeout: 1000 })
  }).toPass()
  await expect(row.getByText('honeypot')).toBeVisible()
  expect(await sinkRequests(baseURL!, namespace)).toHaveLength(0)
})
