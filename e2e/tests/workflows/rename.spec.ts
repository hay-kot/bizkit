import type { Page } from '@playwright/test'

import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' })

test("a project renamed from its group's menu shows its new name everywhere without a reload", async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  await sidebar(page).getByRole('button', { name: `${world.project.name} options` }).click()
  await page.getByRole('menuitem', { name: 'Rename project' }).click()

  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('Renamed site')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(dialog).toBeHidden()
  await expect(sidebar(page).getByRole('button', { name: 'Renamed site', exact: true })).toBeVisible()

  await sidebar(page).getByRole('link', { name: 'Projects' }).click()
  await expect(page.getByRole('link', { name: 'Renamed site' })).toBeVisible()
})

test('a project renamed from the Projects list updates the sidebar', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('button', { name: `Rename ${world.project.name}` }).click()
  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('From the list')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('link', { name: 'From the list' })).toBeVisible()
  await expect(sidebar(page).getByRole('button', { name: 'From the list', exact: true })).toBeVisible()
})

test("the rename dialog shows the server's field error and keeps what was typed", async ({ page, world }) => {
  await page.route(`**/api/v1/workspaces/${world.workspace.id}/projects/${world.project.id}`, (route) =>
    route.request().method() === 'PATCH'
      ? route.fulfill({
          status: 422,
          json: { error: { code: 'invalid', message: 'invalid input', fields: { name: ['must be 1 to 120 characters'] } } },
        })
      : route.continue(),
  )
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  await sidebar(page).getByRole('button', { name: `${world.project.name} options` }).click()
  await page.getByRole('menuitem', { name: 'Rename project' }).click()
  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('Too odd')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(dialog).toContainText('Name must be 1 to 120 characters.')
  await expect(dialog.getByLabel('name')).toHaveValue('Too odd')
})
