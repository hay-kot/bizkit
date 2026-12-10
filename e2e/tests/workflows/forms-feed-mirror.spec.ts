import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed, mirrorForm } from '../../fixtures/feeds'
import { createForm, postSubmission } from '../../fixtures/forms'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

type Events = { items: { body: string; origin: string; headers: Record<string, string> }[] }

const readEvents = async (baseURL: string, token: string, feedId: string) => {
  const read = await fetch(`${baseURL}/api/v1/feeds/${feedId}/events?after=0`, {
    headers: { Authorization: `Bearer ${token}` },
  })
  expect(read.status).toBe(200)
  return (await read.json()) as Events
}

test('a form mirrored into a feed shows its submissions live and stops when the mirror is removed', async ({
  page,
  world,
  baseURL,
}) => {
  const errors = trackPageErrors(page)
  const project = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Contact' })
  const control = await createFeed(page.request, world, { name: 'Control' })
  await mirrorForm(page.request, world, control.id, form.id)
  const token = world.read_token.secret

  await page.goto(`${project}/forms/${form.id}`)
  await page.getByRole('tab', { name: 'Feed' }).click()
  await expect(page.getByRole('row', { name: /Control.*On/ })).toBeVisible()
  await page.getByRole('combobox', { name: 'Feed', exact: true }).selectOption({ label: 'Create a feed for this form' })
  await page.getByRole('button', { name: 'Mirror', exact: true }).click()
  const row = page.getByRole('row', { name: /Contact submissions/ })
  await expect(row).toBeVisible()
  await expectCleanPage(page, errors)

  await row.getByRole('link', { name: 'Contact submissions' }).click()
  await expect(page.getByRole('heading', { name: 'Contact submissions' })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
  const feedId = page.url().split('/').pop()!

  const marker = `mirror-${world.workspace.id}`
  await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: marker })
  const table = page.getByRole('table', { name: 'Events' })
  await expect(table.getByRole('row', { name: /application\/json/ })).toBeVisible()
  await table.getByRole('row', { name: /application\/json/ }).getByRole('button').first().click()
  const panel = page.getByRole('complementary', { name: 'Event details' })
  await expect(panel.getByLabel('Body')).toContainText(marker)
  await expect(panel.getByLabel('Headers')).toContainText(`x-bizkit-source: forms.form:${form.id}`)

  const events = await readEvents(baseURL!, token, feedId)
  expect(events.items).toHaveLength(1)
  expect(events.items[0]?.origin).toBe(`forms.form:${form.id}`)
  expect(JSON.parse(events.items[0]!.body).data.fields.message).toBe(marker)

  await page.getByRole('tab', { name: 'Setup' }).click()
  await expect(page.getByRole('link', { name: form.id })).toBeVisible()
  await expectCleanPage(page, errors)

  await page.goto(`${project}/forms/${form.id}?tab=feeds.form`)
  await page.getByRole('button', { name: 'Remove Contact submissions' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Remove', exact: true }).click()
  await expect(page.getByRole('row', { name: /Contact submissions/ })).toHaveCount(0)

  await postSubmission(baseURL!, form.public_key, { name: 'Bob', message: `${marker}-after` })
  // One job stores the record in every mirroring feed, so the control feed having it means the removed
  // feed was already passed over.
  await expect
    .poll(async () => (await readEvents(baseURL!, token, control.id)).items.length, { message: 'the control feed gets both' })
    .toBe(2)
  expect((await readEvents(baseURL!, token, feedId)).items).toHaveLength(1)
  await expectCleanPage(page, errors)
})
