import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('retention, the body limit and the event ID source save and read back, and keep all is explicit', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const feed = await createFeed(page.request, world, { name: 'Tuned' })
  const settings = `/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=settings`
  await page.goto(settings)

  const days = page.getByLabel('delete events older than (days)')
  const count = page.getByLabel('keep at most (events)')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await expect(page.getByRole('switch', { name: 'Keep events of any age' })).toHaveAttribute('aria-checked', 'true')
  await expect(days).toBeDisabled()
  await expect(count).toBeDisabled()
  await expect(save).toBeDisabled()

  await page.getByRole('switch', { name: 'Keep events of any age' }).click()
  await expect(days).toBeEnabled()
  await expect(days).toHaveValue('30')
  await days.fill('400')
  await expect(save).toBeDisabled()
  await days.fill('14')
  await page.getByRole('switch', { name: 'Keep any number of events' }).click()
  await count.fill('500')
  await page.getByLabel('largest delivery (bytes)').fill('2048')
  await page.getByLabel('Event ID source').selectOption({ label: 'A header' })
  await page.getByLabel('header name or pointer').fill('X-Delivery-Id')
  await expectCleanPage(page, errors)
  await save.click()
  await expect(save).toBeDisabled()

  await page.reload()
  await expect(page.getByLabel('delete events older than (days)')).toHaveValue('14')
  await expect(page.getByLabel('keep at most (events)')).toHaveValue('500')
  await expect(page.getByLabel('largest delivery (bytes)')).toHaveValue('2048')
  await expect(page.getByLabel('header name or pointer')).toHaveValue('X-Delivery-Id')

  const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
  const post = (body: string) =>
    fetch(ingest, { method: 'POST', headers: { 'x-delivery-id': 'one' }, body })
  expect((await post('x'.repeat(4096))).status).toBe(413)
  expect((await post('small')).status).toBe(200)
  expect((await post('small again')).status).toBe(200)

  await page.getByRole('switch', { name: 'Keep events of any age' }).click()
  await expect(page.getByLabel('delete events older than (days)')).toBeDisabled()
  await page.getByRole('button', { name: 'Save', exact: true }).click()
  await expect(page.getByRole('button', { name: 'Save', exact: true })).toBeDisabled()
  await page.reload()
  await expect(page.getByRole('switch', { name: 'Keep events of any age' })).toHaveAttribute('aria-checked', 'true')
  await expect(page.getByLabel('keep at most (events)')).toHaveValue('500')

  await page.getByRole('tab', { name: 'Events' }).click()
  await expect(page.getByRole('table', { name: 'Events' }).getByRole('row')).toHaveCount(2)
  await expectCleanPage(page, errors)
})

test('a cleared event ID source stores every delivery again', async ({ page, world, baseURL }) => {
  const feed = await createFeed(page.request, world, { name: 'Dedupe' })
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=settings`)
  const source = page.getByLabel('Event ID source')
  const save = page.getByRole('button', { name: 'Save', exact: true })
  await source.selectOption({ label: 'A header' })
  await page.getByLabel('header name or pointer').fill('X-Delivery-Id')
  await save.click()
  await expect(save).toBeDisabled()

  await page.reload()
  await source.selectOption({ label: 'Not set' })
  await expect(page.getByLabel('header name or pointer')).toBeDisabled()
  await save.click()
  await expect(save).toBeDisabled()
  await page.reload()
  await expect(source).toHaveValue('none')

  const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
  const post = (body: string) => fetch(ingest, { method: 'POST', headers: { 'x-delivery-id': 'same' }, body })
  expect((await post('one')).status).toBe(200)
  expect((await post('two')).status).toBe(200)
  await page.getByRole('tab', { name: 'Events' }).click()
  await expect(page.getByRole('table', { name: 'Events' }).getByRole('row')).toHaveCount(3)
})
