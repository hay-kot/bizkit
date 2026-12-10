import AxeBuilder from '@axe-core/playwright'

import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('an admin creates a project', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('button', { name: 'New project' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('Docs site')
  await page.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('link', { name: 'Docs site' })).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
})

test('a failed create keeps the dialog and what was typed', async ({ page, world }) => {
  await page.route('**/api/v1/workspaces/*/projects', async (route) => {
    if (route.request().method() !== 'POST') return route.continue()
    await route.fulfill({
      status: 409,
      contentType: 'application/json',
      body: JSON.stringify({ error: { code: 'conflict', message: 'that slug is taken' } }),
    })
  })
  await page.goto(`/w/${world.workspace.id}/projects`)
  await page.getByRole('button', { name: 'New project' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill(world.project.name)
  await page.getByRole('button', { name: 'Create project' }).click()
  await expect(page.getByRole('dialog').getByRole('alert')).toContainText('slug is taken')
  await expect(page.getByRole('dialog').getByLabel('name')).toHaveValue(world.project.name)
})

test('an admin creates a token and sees the secret once', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings?tab=tokens`)
  await page.getByRole('button', { name: 'New token' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('ci')
  await page.getByRole('dialog').getByLabel('Access').selectOption('write')
  await page.getByRole('button', { name: 'Create token' }).click()

  const secret = await page.getByRole('dialog').getByLabel('API token').textContent()
  expect(secret).toMatch(/^bk_/)
  await page.getByRole('button', { name: 'Done' }).click()

  await expect(page.getByRole('row', { name: /ci/ })).toBeVisible()
  await expect(page.getByText(secret!)).toHaveCount(0)
  await page.reload()
  await expect(page.getByText(secret!)).toHaveCount(0)
})

test('an admin creates an invite link and sees it once', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings?tab=invites`)
  await page.getByRole('button', { name: 'New invite link' }).first().click()
  await page.getByRole('button', { name: 'Create link' }).click()
  await expect(page.getByRole('dialog').getByLabel('Invite link')).toContainText('/invite/')
  await page.getByRole('button', { name: 'Done' }).click()
  await expect(page.getByLabel('Invite link', { exact: true })).toHaveCount(0)
})

test('putting a secret lists its name and never its value', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  await page.getByRole('button', { name: 'Set secret' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('STRIPE_KEY')
  await page.getByRole('dialog').getByLabel('value').fill('sk_live_hunter2')
  await page.getByRole('button', { name: 'Save secret' }).click()

  await expect(page.getByRole('row', { name: /STRIPE_KEY/ })).toBeVisible()
  await expect(page.getByText('sk_live_hunter2')).toHaveCount(0)
  await page.reload()
  await expect(page.getByText('STRIPE_KEY')).toBeVisible()
  await expect(page.getByText('sk_live_hunter2')).toHaveCount(0)

  // The row actions are icons alone: each keeps its name for a screen reader and shows it on hover.
  const remove = page.getByRole('button', { name: 'Delete STRIPE_KEY' })
  await expect(remove).toHaveAttribute('title', 'Delete STRIPE_KEY')
  await expect(page.getByRole('button', { name: 'Replace STRIPE_KEY' })).toHaveAttribute('title', 'Replace STRIPE_KEY')
  const results = await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa']).analyze()
  expect(results.violations.map((v) => v.id)).toEqual([])

  await remove.click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete secret' }).click()
  await expect(page.getByRole('row', { name: /STRIPE_KEY/ })).toHaveCount(0)
})

test('an admin renames and deletes a workspace', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings`)
  await page.getByLabel('workspace name').fill('Renamed')
  await page.getByRole('button', { name: 'Save' }).click()
  await expect(page.getByRole('button', { name: 'Renamed' }).first()).toBeVisible()

  await page.getByRole('button', { name: 'Delete workspace' }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Delete workspace' }).click()
  await expect(page).toHaveURL('/')
  await expect(page.getByRole('heading', { name: 'You have no workspaces yet' })).toBeVisible()
})

test.describe('as a member', () => {
  test.use({ as: 'member' })

  test('does not see settings in the sidebar, and cannot open them', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}/projects`)
    await expect(page.getByRole('link', { name: 'Projects', exact: true })).toBeVisible()
    await expect(page.getByRole('link', { name: 'Settings' })).toHaveCount(0)
    await page.goto(`/w/${world.workspace.id}/settings`)
    await expect(page.getByRole('heading', { name: 'Only admins can open settings' })).toBeVisible()
  })

  test('can leave a workspace from the home page', async ({ page, world }) => {
    await page.goto('/')
    await page.getByRole('button', { name: `Leave ${world.workspace.name}` }).click()
    await page.getByRole('dialog').getByRole('button', { name: 'Leave workspace' }).click()
    await expect(page.getByRole('heading', { name: 'You have no workspaces yet' })).toBeVisible()
  })
})

test('an admin changes a member role and the change sticks', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings?tab=members`)
  const row = page.getByRole('row', { name: new RegExp(world.member.email) })
  await expect(row).toBeVisible()
  const saved = page.waitForResponse((r) => r.request().method() === 'PATCH' && r.url().includes('/members/'))
  await row.getByRole('combobox').selectOption('admin')
  expect((await saved).ok()).toBe(true)
  await page.reload()
  await expect(page.getByRole('row', { name: new RegExp(world.member.email) }).getByRole('combobox')).toHaveValue('admin')
})

test('features lists the installed scripts module', async ({ page, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings?tab=features`)
  await expect(page.getByText('Run your own JavaScript when forms and feeds do something')).toBeVisible()
  await expect(page.getByRole('heading', { name: 'No modules to turn on or off' })).toHaveCount(0)
})

test('a signed-in user creates a workspace and lands in it', async ({ signInAs, namespace }) => {
  const page = await signInAs(`founder-${namespace}@bizkit.test`)
  await page.getByRole('button', { name: 'New workspace' }).first().click()
  await page.getByRole('dialog').getByLabel('name').fill('Launch crew')
  await page.getByRole('button', { name: 'Create workspace' }).click()
  await expect(page).toHaveURL(/\/w\/[^/]+\/projects$/)
  await expect(page.getByRole('heading', { name: 'No projects yet' })).toBeVisible()
  await expect(page.getByRole('button', { name: 'Launch crew' })).toBeVisible()
})
