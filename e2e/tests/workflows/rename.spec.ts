import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('a project renamed from the switcher shows its new name everywhere without a reload', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  const sidebar = page.getByRole('complementary', { name: 'Sidebar' })
  const switcher = sidebar.getByRole('button', { name: world.project.name })
  await switcher.click()
  await page.getByRole('menuitem', { name: 'Rename project' }).click()

  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('Renamed site')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(dialog).toBeHidden()
  await expect(sidebar.getByRole('button', { name: 'Renamed site' })).toBeVisible()

  await sidebar.getByRole('link', { name: 'Projects' }).click()
  await expect(page.getByRole('link', { name: 'Renamed site' })).toBeVisible()
})

test('a project renamed from the Projects list updates the switcher', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('button', { name: `Rename ${world.project.name}` }).click()
  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('From the list')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('link', { name: 'From the list' })).toBeVisible()

  await page.getByRole('link', { name: 'From the list' }).click()
  await expect(page.getByRole('complementary', { name: 'Sidebar' }).getByRole('button', { name: 'From the list' })).toBeVisible()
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
  await page.getByRole('complementary', { name: 'Sidebar' }).getByRole('button', { name: world.project.name }).click()
  await page.getByRole('menuitem', { name: 'Rename project' }).click()
  const dialog = page.getByRole('dialog', { name: 'Rename project' })
  await dialog.getByLabel('name').fill('Too odd')
  await dialog.getByRole('button', { name: 'Save' }).click()
  await expect(dialog).toContainText('Name must be 1 to 120 characters.')
  await expect(dialog.getByLabel('name')).toHaveValue('Too odd')
})

test('the workspace switcher leads an admin to the workspace name', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('complementary', { name: 'Sidebar' }).getByRole('button', { name: world.workspace.name }).click()
  await page.getByRole('menuitem', { name: 'Workspace settings' }).click()
  await expect(page.getByLabel('workspace name')).toHaveValue(world.workspace.name)
})

test.describe('as a member', () => {
  test.use({ as: 'member' })

  test('can rename a project but has no workspace settings item', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    const sidebar = page.getByRole('complementary', { name: 'Sidebar' })
    await sidebar.getByRole('button', { name: world.workspace.name }).click()
    await expect(page.getByRole('menuitem', { name: 'All workspaces' })).toBeVisible()
    await expect(page.getByRole('menuitem', { name: 'Workspace settings' })).toHaveCount(0)
    await page.reload()

    await sidebar.getByRole('button', { name: world.project.name }).click()
    await expect(page.getByRole('menuitem', { name: 'Rename project' })).toBeVisible()
  })
})
