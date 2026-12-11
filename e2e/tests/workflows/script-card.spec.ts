import { createFeed } from '../../fixtures/feeds'
import { createForm, postSubmission } from '../../fixtures/forms'
import { createScript, listScripts } from '../../fixtures/scripts'
import type { Page } from '@playwright/test'

import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const THROWS = 'export default function () {\n  throw new Error("boom")\n}\n'

/** How far the run dot's centre sits from the centre of the script name's first line, in px. */
async function dotOffset(page: Page, name: string) {
  const card = page.locator('.hook-script').filter({ hasText: name })
  await expect(card).toBeVisible()
  return card.evaluate((el) => {
    const dot = el.querySelector('.run-dot')!.getBoundingClientRect()
    const title = el.querySelector('.hook-script-text strong')!
    const line = parseFloat(getComputedStyle(title).lineHeight)
    const top = title.getBoundingClientRect().top
    return Math.abs(dot.top + dot.height / 2 - (top + line / 2))
  })
}

test('the run dot lines up with the script name in every card state', async ({ page, world, baseURL }) => {
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  const hook = 'forms.submission_created'

  const quiet = await createForm(page.request, world, { name: 'Quiet' })
  await createScript(page.request, world, { owner: { kind: 'forms.form', id: quiet.id }, hook, name: 'Never ran' })

  const good = await createForm(page.request, world, { name: 'Good' })
  const goodOwner = { kind: 'forms.form', id: good.id } as const
  await createScript(page.request, world, { owner: goodOwner, hook, name: 'Ran fine' })
  await postSubmission(baseURL!, good.public_key, { name: 'Ada' })
  await expect.poll(async () => (await listScripts(page.request, world, goodOwner))[0]?.last_run?.status).toBe('ok')

  const bad = await createForm(page.request, world, { name: 'Bad' })
  const badOwner = { kind: 'forms.form', id: bad.id } as const
  await createScript(page.request, world, { owner: badOwner, hook, name: 'Throws', source: THROWS })
  await postSubmission(baseURL!, bad.public_key, { name: 'Ada' })
  await expect.poll(async () => (await listScripts(page.request, world, badOwner))[0]?.last_run?.status ?? 'none').not.toMatch(/^(none|ok)$/)

  const feed = await createFeed(page.request, world, { name: 'Hooks' })
  const feedOwner = { kind: 'feeds.feed', id: feed.id } as const
  await createScript(page.request, world, { owner: feedOwner, hook: 'feeds.event_received', name: 'On event' })
  expect((await fetch(`${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`, { method: 'POST', body: '{}' })).status).toBe(200)
  await expect.poll(async () => (await listScripts(page.request, world, feedOwner))[0]?.last_run?.status).toBe('ok')

  for (const width of [1280, 400]) {
    await page.setViewportSize({ width, height: 800 })
    for (const [id, name] of [[quiet.id, 'Never ran'], [good.id, 'Ran fine'], [bad.id, 'Throws']] as const) {
      await page.goto(`${base}/forms/${id}?tab=scripts.form`)
      expect(await dotOffset(page, name), `${name} at ${width}px`).toBeLessThanOrEqual(1)
    }
    await page.goto(`${base}/feeds/${feed.id}?tab=scripts.feed`)
    expect(await dotOffset(page, 'On event'), `feed script at ${width}px`).toBeLessThanOrEqual(1)
  }

  await page.goto(`${base}/forms/${quiet.id}?tab=scripts.form`)
  const enabled = page.locator('.hook-script').getByRole('switch', { name: 'Enabled' })
  await enabled.click()
  await expect(enabled).toHaveAttribute('aria-checked', 'false')
  await expect(page.locator('.hook-script.is-off')).toBeVisible()
  expect(await dotOffset(page, 'Never ran'), 'disabled script').toBeLessThanOrEqual(1)
})
