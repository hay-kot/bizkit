import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { fireTestEvent, sinkRequests } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('a Discord script posts a fired event to the sink and its run hides the secret', async ({
  page,
  world,
  namespace,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const url = `${baseURL}/__test/sink/${namespace}`
  const list = `/w/${world.workspace.id}/p/${world.project.id}/scripts`

  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  await page.getByRole('button', { name: 'Set secret' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('DISCORD_WEBHOOK_URL')
  await page.getByRole('dialog').getByLabel('value').fill(url)
  await page.getByRole('button', { name: 'Save secret' }).click()
  await expect(page.getByRole('row', { name: /DISCORD_WEBHOOK_URL/ })).toBeVisible()

  await page.getByRole('link', { name: 'Scripts', exact: true }).click()
  await expect(page).toHaveURL(list)
  await page.getByRole('button', { name: 'New script' }).first().click()
  const dialog = page.getByRole('dialog', { name: 'New script' })
  await dialog.getByLabel('name', { exact: true }).fill('Notify Discord')
  await dialog.getByLabel('Template').selectOption({ label: 'Post to a Discord webhook' })
  await expect(dialog.getByLabel('Source')).toHaveValue(/ctx\.secrets\.DISCORD_WEBHOOK_URL/)
  await dialog.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('heading', { name: 'Notify Discord' })).toBeVisible()

  // Log the secret too, so the run shows that the server hides it.
  const source = page.getByLabel('Source')
  const edited = (await source.inputValue()).replace('  const text', '  ctx.log("posting to", url);\n  const text')
  await source.fill(edited)
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await save.click()
  await expect(save).toBeDisabled()

  await fireTestEvent(baseURL!, world, { message: `hello ${namespace}` })
  await expect
    .poll(async () => (await sinkRequests(baseURL!, namespace)).length, { message: 'the sink gets a post' })
    .toBe(1)
  const [received] = await sinkRequests(baseURL!, namespace)
  expect(received?.method).toBe('POST')
  const body = JSON.parse(received!.body) as { content: string }
  expect(body.content).toContain(`hello ${namespace}`)
  expect(body.content).toContain('[test.event]')

  const runs = page.getByRole('table', { name: 'Runs' })
  await expect(async () => {
    await page.getByRole('button', { name: 'Refresh runs' }).click()
    await expect(runs.getByRole('row', { name: /Event.*ok/ })).toBeVisible({ timeout: 1000 })
  }).toPass()
  await runs.getByRole('row', { name: /Event.*ok/ }).getByRole('button').click()

  const panel = page.getByRole('complementary', { name: 'Run details' })
  await expect(panel.getByText('ok', { exact: true })).toBeVisible()
  await expect(panel.getByLabel('Logs')).toContainText('[secret:DISCORD_WEBHOOK_URL]')
  await expect(panel).not.toContainText(url)
  await expect(panel).not.toContainText(namespace)
  await expectCleanPage(page, errors)
})

test('saving a script with a syntax error shows the error and keeps the source', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/scripts?new=1`)
  const dialog = page.getByRole('dialog', { name: 'New script' })
  await dialog.getByLabel('name', { exact: true }).fill('Broken later')
  await dialog.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('heading', { name: 'Broken later' })).toBeVisible()

  await page.getByLabel('Source').fill('export default (')
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('alert').filter({ hasText: /^Source / })).toBeVisible()
  await expect(page.getByLabel('Source')).toHaveValue('export default (')
  await page.reload()
  await expect(page.getByLabel('Source')).toHaveValue(/export default async function/)
})

test('a script can be disabled and deleted', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/scripts?new=1`)
  await page.getByRole('dialog').getByLabel('name', { exact: true }).fill('Short lived')
  await page.getByRole('button', { name: 'Create script' }).click()
  await expect(page.getByRole('heading', { name: 'Short lived' })).toBeVisible()

  await page.getByRole('switch', { name: 'Enabled' }).click()
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeDisabled()
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/scripts`)
  await expect(page.getByRole('row', { name: /Short lived.*Disabled/ })).toBeVisible()

  await page.getByRole('link', { name: 'Short lived' }).click()
  await page.getByRole('button', { name: 'Delete script' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete script' }).click()
  await expect(page.getByRole('heading', { name: 'No scripts yet' })).toBeVisible()
})

test('the scripts link goes away while the module is off', async ({ page, world }) => {
  const list = `/w/${world.workspace.id}/p/${world.project.id}/scripts`
  await page.goto(list)
  await expect(page.getByRole('link', { name: 'Scripts', exact: true })).toBeVisible()
  await page.goto(`/w/${world.workspace.id}/settings?tab=features`)
  await page.getByRole('switch', { name: 'scripts' }).click()
  await expect(page.getByRole('switch', { name: 'scripts' })).toHaveAttribute('aria-checked', 'false')
  await expect(page.getByRole('link', { name: 'Scripts', exact: true })).toHaveCount(0)
  await page.goto(list)
  await expect(page.getByRole('heading', { name: 'This module is turned off in this workspace' })).toBeVisible()
})
