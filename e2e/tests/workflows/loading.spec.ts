import type { Page } from '@playwright/test'

import { createFeed } from '../../fixtures/feeds'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

/** Counts the API reads whose path ends with `suffix`, from now on. */
function countReads(page: Page, suffix: string) {
  let count = 0
  page.on('request', (request) => {
    const url = new URL(request.url())
    if (request.method() === 'GET' && url.pathname.endsWith(suffix)) count += 1
  })
  return () => count
}

test('a cold load shows the whole shell with the first page, even on a slow API', async ({ page, world }) => {
  await page.route('**/api/v1/**', async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 300))
    await route.continue()
  })
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)

  // The first frame that has the page's heading: polled every animation frame, so nothing lands between checks.
  const first = await page.waitForFunction(
    () => {
      if (!document.querySelector('main h1')) return undefined
      return {
        links: [...document.querySelectorAll('.side-nav a.side-link')].map((a) => a.textContent),
        switchers: [...document.querySelectorAll('.side-ws, .side-group-toggle')].map((s) => s.textContent),
      }
    },
    undefined,
    { polling: 'raf' },
  )
  const shell = await first.jsonValue()
  expect(shell?.links).toEqual(['Projects', 'Settings', 'Secrets', 'Forms', 'Feeds'])
  expect(shell?.switchers.join(' ')).toContain(world.project.name)
  expect(shell?.switchers.join(' ')).not.toContain(world.project.id)
})

test('moving between pages and tabs does not read the same lists again', async ({ page, world }) => {
  const feed = await createFeed(page.request, world, { name: 'Steady' })
  const base = `/w/${world.workspace.id}/p/${world.project.id}`
  await page.goto(`${base}/secrets`)
  await expect(page.getByRole('heading', { name: 'Secrets', level: 1 })).toBeVisible()
  const nav = page.getByRole('navigation', { name: 'Pages' })
  await expect(nav.getByRole('link', { name: 'Feeds' })).toBeVisible()

  const projects = countReads(page, `/workspaces/${world.workspace.id}/projects`)
  const features = countReads(page, `/workspaces/${world.workspace.id}/features`)
  const feedReads = countReads(page, `/feeds/${feed.id}`)

  await nav.getByRole('link', { name: 'Forms' }).click()
  await expect(page.getByRole('heading', { name: 'Forms', level: 1 })).toBeVisible()
  await nav.getByRole('link', { name: 'Feeds' }).click()
  await page.getByRole('link', { name: 'Steady' }).click()
  await expect(page.getByRole('heading', { name: 'Steady', level: 1 })).toBeVisible()
  await page.getByRole('tab', { name: 'Setup' }).click()
  await expect(page.getByRole('heading', { name: 'No mirrored sources' })).toBeVisible()
  await page.getByRole('tab', { name: 'Events' }).click()
  await expect(page.getByRole('heading', { name: 'Events', exact: true })).toBeVisible()

  expect(projects()).toBe(0)
  expect(features()).toBe(0)
  expect(feedReads()).toBe(1)
})
