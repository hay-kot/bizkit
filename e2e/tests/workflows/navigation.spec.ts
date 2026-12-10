import type { Page } from '@playwright/test'

import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

const sidebar = (page: Page) => page.getByRole('complementary', { name: 'Sidebar' })
const pages = (page: Page) => sidebar(page).getByRole('navigation', { name: 'Pages' })

/** Adds a project through the API as the signed-in page. */
async function addProject(page: Page, ws: string, name: string) {
  const response = await page.request.post(`/api/v1/workspaces/${ws}/projects`, { data: { name } })
  if (!response.ok()) throw new Error(`creating a project answered ${response.status()}`)
  return (await response.json()) as { id: string; name: string }
}

test('the workspace comes first, then its projects, each with its own pages', async ({ page, world }) => {
  const app = await addProject(page, world.workspace.id, 'App')
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/forms`)

  // The workspace button sits above the nav; the nav lists workspace pages, then the Projects title and groups.
  const order = await sidebar(page).evaluate((side) =>
    [...side.querySelectorAll('.side-ws, .side-block a, .side-title, .side-group-toggle')].map((el) => el.textContent?.trim()),
  )
  expect(order).toEqual([
    expect.stringContaining(world.workspace.name),
    'Projects',
    'Settings',
    'Projects',
    // Projects come sorted by name.
    expect.stringContaining('App'),
    expect.stringContaining(world.project.name),
  ])
  const open = pages(page).getByRole('group', { name: world.project.name, exact: true })
  await expect(open.getByRole('button', { name: world.project.name, exact: true })).toHaveAttribute('aria-expanded', 'true')
  const other = pages(page).getByRole('group', { name: app.name, exact: true })
  await expect(other.getByRole('button', { name: app.name, exact: true })).toHaveAttribute('aria-expanded', 'false')
  await expect(other.getByRole('link')).toHaveCount(0)
})

test('a page outside any project shows no module link', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/projects`)
  await expect(pages(page).getByRole('group', { name: world.project.name, exact: true })).toBeVisible()
  for (const name of ['Secrets', 'Forms', 'Feeds']) {
    await expect(pages(page).getByRole('link', { name, exact: true })).toHaveCount(0)
  }
})

test("opening another project's group switches to its first page and keeps the choice", async ({ page, world }) => {
  const app = await addProject(page, world.workspace.id, 'App')
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/forms`)
  await pages(page).getByRole('button', { name: 'App', exact: true }).click()
  await expect(page).toHaveURL(`/w/${world.workspace.id}/p/${app.id}/secrets`)
  const group = pages(page).getByRole('group', { name: 'App', exact: true })
  await expect(group.getByRole('link', { name: 'Secrets' })).toHaveAttribute('aria-current', 'page')

  // Closing a group keeps it closed over a reload, even while its project is open.
  await group.getByRole('button', { name: 'App', exact: true }).click()
  await expect(group.getByRole('link')).toHaveCount(0)
  await page.reload()
  await expect(pages(page).getByRole('group', { name: 'App', exact: true }).getByRole('button', { name: 'App', exact: true })).toHaveAttribute('aria-expanded', 'false')
})

test('the palette lists each project page under its project', async ({ page, world }) => {
  await addProject(page, world.workspace.id, 'App')
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('button', { name: /^Search/ }).click()
  await page.getByRole('combobox', { name: 'Search pages and actions' }).fill('App > Forms')
  await expect(page.getByRole('option', { name: /App > Forms/ })).toBeVisible()
})

test.describe('the workspace menu', () => {
  test('gives an admin the settings, members and the other workspaces', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/projects`)
    await sidebar(page).getByRole('button', { name: world.workspace.name }).click()
    const menu = page.getByRole('menu', { name: 'Workspace' })
    await expect(menu.getByRole('menuitem')).toHaveText([
      new RegExp(world.workspace.name),
      'Workspace settings',
      'Members',
      'All workspaces',
      'New workspace',
    ])
    await menu.getByRole('menuitem', { name: 'Members' }).click()
    await expect(page).toHaveURL(`/w/${world.workspace.id}/settings?tab=members`)
  })

  test.describe('as a member', () => {
    test.use({ as: 'member' })

    test('has no settings items, and can still rename a project', async ({ page, world }) => {
      await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
      await sidebar(page).getByRole('button', { name: world.workspace.name }).click()
      const menu = page.getByRole('menu', { name: 'Workspace' })
      await expect(menu.getByRole('menuitem', { name: 'All workspaces' })).toBeVisible()
      await expect(menu.getByRole('menuitem', { name: 'Workspace settings' })).toHaveCount(0)
      await expect(menu.getByRole('menuitem', { name: 'Members' })).toHaveCount(0)
      await page.reload()
      await sidebar(page).getByRole('button', { name: `${world.project.name} options` }).click()
      await expect(page.getByRole('menuitem', { name: 'Rename project' })).toBeVisible()
    })
  })
})

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } })

  test('the drawer holds the same tree, and following a link closes it', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    await page.getByRole('button', { name: 'Menu', exact: true }).click()
    await expect(sidebar(page).getByRole('button', { name: world.workspace.name })).toBeVisible()
    const group = pages(page).getByRole('group', { name: world.project.name, exact: true })
    await group.getByRole('link', { name: 'Feeds' }).click()
    await expect(page).toHaveURL(`/w/${world.workspace.id}/p/${world.project.id}/feeds`)
    await expect(sidebar(page)).toBeHidden()
  })
})
