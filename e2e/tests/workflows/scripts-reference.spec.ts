import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { createForm } from '../../fixtures/forms'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('the API reference of an editor lists what its hook point gives', async ({ page, world }) => {
  const errors = trackPageErrors(page)
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const form = await createForm(page.request, world, { name: 'Contact' })
  const feed = await createFeed(page.request, world, { name: 'Repo events' })
  const reference = page.getByRole('complementary', { name: 'API reference' })
  const toggle = page.getByRole('button', { name: 'API reference' })

  await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
  await expect(reference).toBeHidden()
  await toggle.click()
  await expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await expect(reference.getByRole('region', { name: 'Input' }).getByText('fields', { exact: true })).toBeVisible()
  await expect(reference.getByText("{ action: 'reject', errors: { field: ['message'] } }")).toBeVisible()
  const ctx = reference.getByRole('region', { name: 'ctx' })
  await expect(ctx.getByText('ctx.log(...values)')).toBeVisible()
  await expect(ctx.getByText(/ctx\.fetch/)).toHaveCount(0)
  await expect(ctx.getByText(/ctx\.secrets/)).toHaveCount(0)
  await expect(reference.getByRole('region', { name: 'Globals' }).getByText(/crypto\.hmac/)).toBeVisible()
  await expect(reference.getByRole('region', { name: 'Limits' }).getByText('50 ms')).toBeVisible()
  await expectCleanPage(page, errors)

  await toggle.click()
  await expect(reference).toBeHidden()

  await page.goto(`${base}/feeds/${feed.id}/scripts/feeds.event_received`)
  await toggle.click()
  await expect(reference.getByRole('region', { name: 'Input' }).getByText('event.body', { exact: true })).toBeVisible()
  await expect(reference.getByText('The return value is ignored.')).toBeVisible()
  const feedCtx = reference.getByRole('region', { name: 'ctx' })
  await expect(feedCtx.getByText(/^await ctx\.fetch\(url/)).toBeVisible()
  await expect(feedCtx.getByText('ctx.secrets.NAME')).toBeVisible()
  await expect(reference.getByRole('region', { name: 'Limits' }).getByText('5 per run')).toBeVisible()
  await expectCleanPage(page, errors)
})
