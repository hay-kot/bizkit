import AxeBuilder from '@axe-core/playwright'

import { expect, test } from '../../fixtures/test'

test.describe('the sidebar, signed in', () => {
  test.use({ persona: 'team' })

  test('lists the workspace pages, then each project with its own pages, and marks the current page', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const pages = page.getByRole('complementary', { name: 'Sidebar' }).getByRole('navigation', { name: 'Pages' })
    const workspaceLinks = pages.locator('.side-block').getByRole('link')
    await expect(workspaceLinks).toHaveText(['Projects', 'Settings'])
    const project = pages.getByRole('group', { name: world.project.name, exact: true })
    await expect(project.getByRole('link')).toHaveText(['Secrets', 'Forms', 'Feeds'])
    await expect(project.getByRole('link', { name: 'Secrets' })).toHaveAttribute('aria-current', 'page')

    await project.getByRole('link', { name: 'Forms' }).click()
    await expect(project.getByRole('link', { name: 'Forms' })).toHaveAttribute('aria-current', 'page')
    await expect(project.getByRole('link', { name: 'Secrets' })).not.toHaveAttribute('aria-current', 'page')
  })

  test('drops the nav entry of a module the workspace turned off', async ({ page, world }) => {
    const pages = page.getByRole('navigation', { name: 'Pages' })
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    await expect(pages.getByRole('link', { name: 'Forms' })).toBeVisible()
    await page.goto(`/w/${world.workspace.id}/settings?tab=features`)
    await page.getByRole('switch', { name: 'forms' }).click()
    await expect(page.getByRole('switch', { name: 'forms' })).toHaveAttribute('aria-checked', 'false')
    // Settings is outside the project, so its group is closed; opening it shows the pages without a reload.
    await pages.getByRole('button', { name: world.project.name, exact: true }).click()
    await expect(pages.getByRole('link', { name: 'Feeds' })).toBeVisible()
    await expect(pages.getByRole('link', { name: 'Forms' })).toHaveCount(0)
  })

  test('resizes from its edge, keeps the width over a reload and resets with Home', async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 })
    await page.goto('/')
    const edge = page.getByRole('separator', { name: 'Resize sidebar' })
    const sidebar = page.getByRole('complementary', { name: 'Sidebar' })
    await expect(edge).toHaveAttribute('aria-valuenow', '240')
    await edge.focus()
    await page.keyboard.press('ArrowRight')
    await expect(edge).toHaveAttribute('aria-valuenow', '256')
    expect((await sidebar.boundingBox())?.width).toBe(256)

    await page.reload()
    await expect(edge).toHaveAttribute('aria-valuenow', '256')
    await edge.focus()
    await page.keyboard.press('Home')
    await expect(edge).toHaveAttribute('aria-valuenow', '240')
    expect((await sidebar.boundingBox())?.width).toBe(240)
  })
})

test.describe('the sidebar drawer on a phone', () => {
  test.use({ persona: 'team', viewport: { width: 390, height: 800 } })

  test('shows no sidebar until Menu opens it', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const sidebar = page.getByRole('complementary', { name: 'Sidebar' })
    const menu = page.getByRole('button', { name: 'Menu', exact: true })
    await expect(sidebar).toBeHidden()
    await expect(page.getByRole('separator', { name: 'Resize sidebar' })).toBeHidden()
    await expect(menu).toHaveAttribute('aria-expanded', 'false')

    await menu.click()
    await expect(sidebar).toBeVisible()
    await expect(menu).toHaveAttribute('aria-expanded', 'true')
    await expect(menu).toHaveAttribute('aria-controls', 'sidebar')
    await expect(sidebar.locator(':focus')).toHaveCount(1)
    const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()
    expect(results.violations.map((v) => v.id)).toEqual([])
  })

  test('closes on Escape and gives the focus back to Menu', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const menu = page.getByRole('button', { name: 'Menu', exact: true })
    await menu.click()
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeVisible()
    await page.keyboard.press('Escape')
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeHidden()
    await expect(menu).toBeFocused()
  })

  test('closes on a click outside it', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    await page.getByRole('button', { name: 'Menu', exact: true }).click()
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeVisible()
    await page.mouse.click(380, 700)
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeHidden()
  })

  test('keeps Tab out of the page behind it while open', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const stage = page.locator('.stage')
    await page.getByRole('button', { name: 'Menu', exact: true }).click()
    await expect(stage).toHaveJSProperty('inert', true)
    await page.keyboard.press('Escape')
    await expect(stage).toHaveJSProperty('inert', false)
  })

  test('closes when the window widens past the drawer width', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const menu = page.getByRole('button', { name: 'Menu', exact: true })
    await menu.click()
    await page.setViewportSize({ width: 1440, height: 900 })
    await expect(page.locator('.stage')).toHaveJSProperty('inert', false)
    await page.setViewportSize({ width: 390, height: 844 })
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeHidden()
    await expect(menu).toHaveAttribute('aria-expanded', 'false')
  })

  test('closes after a link is followed', async ({ page, world }) => {
    const base = `/w/${world.workspace.id}/p/${world.project.id}`
    await page.goto(`${base}/secrets`)
    await page.getByRole('button', { name: 'Menu', exact: true }).click()
    await page.getByRole('navigation', { name: 'Pages' }).getByRole('link', { name: 'Forms' }).click()
    await expect(page).toHaveURL(`${base}/forms`)
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toBeHidden()
  })
})

test.describe('signed out', () => {
  test('the sign-in page has a brand row and no sidebar', async ({ page }) => {
    await page.goto('/sign-in')
    await expect(page.getByRole('link', { name: 'bizkit' })).toBeVisible()
    await expect(page.getByRole('complementary', { name: 'Sidebar' })).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Menu', exact: true })).toHaveCount(0)
  })
})
