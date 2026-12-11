import type { Page } from '@playwright/test'

import { trackPageErrors, expectCleanPage } from '../../fixtures/clean-page'
import { createFeed } from '../../fixtures/feeds'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

type Seen = { kinds: string[]; anims?: { pseudo: string; ms: number; props: string[] }[]; skipped?: boolean }

/**
 * Records each view transition the app starts: its kind (the vt-* class) and its animations, with their times
 * and the properties they animate.
 */
async function recordTransitions(page: Page) {
  await page.addInitScript(() => {
    const seen: unknown[] = []
    ;(window as unknown as { seen: unknown[] }).seen = seen
    const start = Document.prototype.startViewTransition
    if (!start) return
    Document.prototype.startViewTransition = function (this: Document, ...args: Parameters<typeof start>) {
      const run = start.apply(this, args)
      const kinds = [...document.documentElement.classList].filter((c) => c.startsWith('vt-'))
      run.ready.then(
        () =>
          seen.push({
            kinds,
            anims: document
              .getAnimations()
              .map((a) => a.effect as KeyframeEffect)
              .filter((e) => e.pseudoElement?.startsWith('::view-transition'))
              .map((e) => ({
                pseudo: e.pseudoElement,
                ms: Number(e.getTiming().duration),
                props: e.getKeyframes().flatMap((k) => Object.keys(k)),
              })),
          }),
        () => seen.push({ kinds, skipped: true }),
      )
      return run
    }
  })
}

const seen = (page: Page) => page.evaluate(() => (window as unknown as { seen: Seen[] }).seen)
/** A --motion-* duration as the page computes it, in ms. */
const token = (page: Page, name: string) =>
  page.evaluate((n) => {
    const value = getComputedStyle(document.documentElement).getPropertyValue(n).trim()
    return value.endsWith('ms') ? parseFloat(value) : parseFloat(value) * 1000
  }, name)

/** Waits for the next recorded transition after `count`, and returns it. */
async function next(page: Page, count: number) {
  await expect.poll(async () => (await seen(page)).length).toBeGreaterThan(count)
  return (await seen(page))[count]!
}

const timeOf = (entry: Seen, pseudo: string) => entry.anims?.find((a) => a.pseudo === pseudo)?.ms

test.describe('with motion on', () => {
  test.use({ contextOptions: { reducedMotion: 'no-preference' } })

  test('pages, panels and live rows move fast, tabs swap at once, and the first load does not', async ({ page, world, baseURL }) => {
    const errors = trackPageErrors(page)
    await recordTransitions(page)
    const feed = await createFeed(page.request, world, { name: 'Moves' })
    const ingest = `${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`
    expect((await fetch(ingest, { method: 'POST', body: '{"n":1}' })).status).toBe(200)

    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}`)
    const table = page.getByRole('table', { name: 'Events' })
    await expect(table.getByRole('row')).toHaveCount(2)
    // The first load: no input yet, so every duration is 0 and nothing has moved.
    expect(await page.evaluate(() => 'motion' in document.documentElement.dataset)).toBe(false)
    expect(await token(page, '--motion-page')).toBe(0)
    expect(await seen(page)).toEqual([])
    await expect(table.locator('.tr.is-new')).toHaveCount(0)

    // A tab change swaps the panel at once, at its new height: no view transition and nothing animating in
    // the panel. Only the underline slides.
    const ink = page.locator('.tab-ink')
    const before = await ink.evaluate((el) => getComputedStyle(el).transform)
    for (const name of ['Setup', 'Rejections', 'Settings', 'Events']) {
      await page.getByRole('tab', { name }).click()
      const panel = page.getByRole('tabpanel', { name })
      await expect(panel).toBeVisible()
      expect(await panel.evaluate((el) => el.getAnimations({ subtree: true }).length), name).toBe(0)
      expect(await page.evaluate(() => [...document.documentElement.classList].filter((c) => c.startsWith('vt-')))).toEqual([])
    }
    expect(await seen(page)).toEqual([])
    expect(await ink.evaluate((el) => getComputedStyle(el).transitionDuration)).toBe('0.12s')
    await page.getByRole('tab', { name: 'Setup' }).click()
    await expect.poll(() => ink.evaluate((el) => getComputedStyle(el).transform)).not.toBe(before)
    await page.getByRole('tab', { name: 'Events' }).click()

    // The side panel slides in and out.
    await table.getByRole('row').nth(1).getByRole('button').first().click()
    const opened = await next(page, 0)
    expect(opened.kinds).toEqual(['vt-panel'])
    expect(timeOf(opened, '::view-transition-new(panel)')).toBe(150)
    await page.getByRole('complementary', { name: 'Event details' }).getByRole('button', { name: 'Close' }).click()
    const shut = await next(page, 1)
    expect(timeOf(shut, '::view-transition-old(panel)')).toBe(150)
    await expect(page.getByRole('complementary', { name: 'Event details' })).toHaveCount(0)

    // A live event fades in; the first one did not.
    expect((await fetch(ingest, { method: 'POST', body: '{"n":2}' })).status).toBe(200)
    await expect(table.locator('.tr.is-new')).toHaveCount(1)
    expect(await table.locator('.tr.is-new').evaluate((el) => getComputedStyle(el).animationDuration)).toBe('0.15s')

    // Another row in an open panel swaps the panel's content in place: the panel does not morph its size.
    await table.getByRole('row').nth(1).getByRole('button').first().click()
    await next(page, 2)
    await table.getByRole('row').nth(2).getByRole('button').first().click()
    const swapped = await next(page, 3)
    expect(swapped.kinds).toEqual(['vt-panel'])

    // A new page fades and rises in; the sidebar is not part of the transition.
    await page.getByRole('complementary', { name: 'Sidebar' }).getByRole('link', { name: 'Forms' }).click()
    const moved = await next(page, 4)
    expect(moved.kinds).toEqual(['vt-page'])
    expect(timeOf(moved, '::view-transition-new(page)')).toBe(180)
    expect(timeOf(moved, '::view-transition-old(page)')).toBe(120)
    await expect(page.getByRole('heading', { name: 'Forms', level: 1 })).toBeVisible()

    // No transition morphs a box: no group animation, and nothing animates a size.
    const anims = (await seen(page)).flatMap((entry) => entry.anims ?? [])
    expect(anims.filter((a) => a.pseudo.startsWith('::view-transition-group'))).toEqual([])
    expect(anims.filter((a) => a.props.some((p) => /width|height/i.test(p)))).toEqual([])
    expect(anims.every((a) => a.ms <= 200)).toBe(true)
    await expectCleanPage(page, errors)
  })

  test('the phone drawer slides in and out over a fading scrim', async ({ page, world }) => {
    await recordTransitions(page)
    await page.setViewportSize({ width: 400, height: 800 })
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const menu = page.getByRole('button', { name: 'Menu', exact: true })
    await menu.click()
    const opened = await next(page, 0)
    expect(opened.kinds).toEqual(['vt-drawer'])
    expect(timeOf(opened, '::view-transition-new(drawer)')).toBe(150)
    expect(timeOf(opened, '::view-transition-new(scrim)')).toBe(150)
    await page.keyboard.press('Escape')
    const shut = await next(page, 1)
    expect(timeOf(shut, '::view-transition-old(drawer)')).toBe(150)
    await expect(menu).toBeFocused()
  })
})

test('reduced motion turns every animation off', async ({ page, world }) => {
  await recordTransitions(page)
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  await page.getByRole('complementary', { name: 'Sidebar' }).getByRole('link', { name: 'Forms' }).click()
  await expect(page.getByRole('heading', { name: 'Forms', level: 1 })).toBeVisible()
  expect(await page.evaluate(() => 'motion' in document.documentElement.dataset)).toBe(true)
  expect(await token(page, '--motion-page')).toBe(0)
  expect(await token(page, '--motion-base')).toBe(0)
  expect(await seen(page)).toEqual([])
})
