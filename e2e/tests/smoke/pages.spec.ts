import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { createFeed, mirrorForm } from '../../fixtures/feeds'
import { createForm, postSubmission } from '../../fixtures/forms'
import { createScript, sourceBox } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

const SIGN_IN_ERRORS = {
  not_allowed: "That Google account can't sign in here.",
  expired: 'That sign-in took too long or was already used.',
  failed: 'Google sign-in failed.',
  unavailable: "Sign-in isn't available right now.",
}

test.describe('signed out', () => {
  test('the sign-in page is clean', async ({ page }) => {
    const errors = trackPageErrors(page)
    await page.goto('/sign-in')
    await expect(page.getByRole('heading', { name: 'Sign in to bizkit' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  for (const [code, words] of Object.entries(SIGN_IN_ERRORS)) {
    test(`the sign-in page says what ?error=${code} means`, async ({ page }) => {
      const errors = trackPageErrors(page)
      await page.goto(`/sign-in?error=${code}`)
      await expect(page.getByRole('alert')).toContainText(words)
      await expectCleanPage(page, errors)
    })
  }

  test('app pages send you to sign in and back', async ({ page }) => {
    await page.goto('/account')
    await expect(page).toHaveURL(/\/sign-in\?next=%2Faccount$/)
  })

  test('a link that is not an invite says so', async ({ page }) => {
    const errors = trackPageErrors(page)
    await page.goto('/invite/not-a-real-token')
    await expect(page.getByRole('alert')).toContainText("This invite link doesn't work")
    await expectCleanPage(page, errors)
  })
})

test.describe('an invite link, signed out', () => {
  test.use({ persona: 'team', as: 'none' })

  test('shows the workspace and a way to sign in', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(new URL(world.invite.url).pathname)
    await expect(page.getByText(world.workspace.name)).toBeVisible()
    await expect(page.getByRole('link', { name: 'Sign in with Google to join' })).toBeVisible()
    await expectCleanPage(page, errors)
  })
})

test.describe('as an admin', () => {
  test.use({ persona: 'team' })

  test('the workspace list is clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto('/')
    await expect(page.getByRole('link', { name: world.workspace.name })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the new workspace dialog is clean', async ({ page }) => {
    const errors = trackPageErrors(page)
    await page.goto('/?new=1')
    await expect(page.getByRole('dialog', { name: 'New workspace' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the account page is clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto('/account')
    await expect(page.getByText(world.admin.email)).toBeVisible()
    await expect(page.getByText('This device')).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('a workspace address lands on the first project page', async ({ page, world }) => {
    await page.goto(`/w/${world.workspace.id}`)
    await expect(page).toHaveURL(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
  })

  test('the projects page is clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/projects`)
    await expect(page.getByRole('link', { name: world.project.name })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the secrets page is clean, empty and with a dialog open', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    await expect(page.getByRole('heading', { name: 'No secrets yet' })).toBeVisible()
    await expectCleanPage(page, errors)
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets?new=1`)
    await expect(page.getByRole('dialog', { name: 'Set secret' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  for (const tab of ['general', 'members', 'invites', 'tokens', 'features']) {
    test(`the settings ${tab} section is clean`, async ({ page, world }) => {
      const errors = trackPageErrors(page)
      await page.goto(`/w/${world.workspace.id}/settings?tab=${tab}`)
      await expect(page.getByRole('tab', { selected: true })).toBeVisible()
      await expect(page.getByRole('tabpanel').locator('.skeleton')).toHaveCount(0)
      await expectCleanPage(page, errors)
    })
  }

  test('the new token dialog opens from the palette link', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/settings?tab=tokens&new=1`)
    await expect(page.getByRole('dialog', { name: 'New API token' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the command palette is clean and lists the create actions', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/projects`)
    await page.getByRole('button', { name: /^Search/ }).click()
    const palette = page.getByRole('dialog', { name: 'Search' })
    await expect(palette.getByRole('option', { name: /New project/ })).toBeVisible()
    await expect(palette.getByRole('option', { name: /New token/ })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the dialogs that show a secret once are clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/settings?tab=tokens`)
    await page.getByRole('button', { name: 'New token' }).first().click()
    await page.getByRole('dialog').getByLabel('name').fill('ci')
    await page.getByRole('button', { name: 'Create token' }).click()
    await expect(page.getByRole('dialog', { name: 'Your new token' })).toBeVisible()
    await expectCleanPage(page, errors)
    await page.getByRole('button', { name: 'Done' }).click()

    await page.goto(`/w/${world.workspace.id}/settings?tab=invites`)
    await page.getByRole('button', { name: 'New invite link' }).first().click()
    await page.getByRole('button', { name: 'Create link' }).click()
    await expect(page.getByRole('dialog', { name: 'Invite link' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('a page that does not exist is clean', async ({ page }) => {
    const errors = trackPageErrors(page)
    await page.goto('/nothing/here')
    await expect(page.getByRole('heading', { name: 'Page not found' })).toBeVisible()
    await expectCleanPage(page, errors)
  })
})

test.describe('as a member', () => {
  test.use({ persona: 'team', as: 'member' })

  test('the workspace list is clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto('/')
    await expect(page.getByRole('link', { name: world.workspace.name })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the projects page has no delete button', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/projects`)
    await expect(page.getByRole('button', { name: `Rename ${world.project.name}` })).toBeVisible()
    await expect(page.getByRole('button', { name: `Delete ${world.project.name}` })).toHaveCount(0)
    await expectCleanPage(page, errors)
  })

  test('the secrets page is clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/secrets`)
    await expect(page.getByRole('heading', { name: 'No secrets yet' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('settings says it is for admins', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(`/w/${world.workspace.id}/settings`)
    await expect(page.getByRole('heading', { name: 'Only admins can open settings' })).toBeVisible()
    await expect(page.getByRole('tab')).toHaveCount(0)
    await expectCleanPage(page, errors)
  })
})

test.describe('script editors, as an admin', () => {
  test.use({ persona: 'team' })

  test('the form and feed editors are clean, new and saved', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    const base = `/w/${world.workspace.id}/p/${world.project.id}`
    const form = await createForm(page.request, world, { name: 'Contact' })
    const feed = await createFeed(page.request, world, { name: 'Repo events' })

    await page.goto(`${base}/forms/${form.id}/scripts/forms.pre_validate`)
    await expect(page.getByRole('heading', { name: 'Contact', level: 1 })).toBeVisible()
    await expect(page.getByLabel('Template')).toBeVisible()
    await sourceBox(page)
    await expectCleanPage(page, errors)

    await createScript(page.request, world, {
      owner: { kind: 'forms.form', id: form.id },
      hook: 'forms.submission_created',
      name: 'Notify',
    })
    await page.goto(`${base}/forms/${form.id}/scripts/forms.submission_created`)
    await expect(page.getByRole('heading', { name: 'Contact', level: 1 })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'No runs yet' })).toBeVisible()
    await sourceBox(page)
    await expectCleanPage(page, errors)

    await page.goto(`${base}/feeds/${feed.id}/scripts/feeds.verify`)
    await expect(page.getByRole('heading', { name: 'Repo events', level: 1 })).toBeVisible()
    await sourceBox(page)
    await expectCleanPage(page, errors)

    await page.getByRole('button', { name: 'API reference' }).click()
    await expect(page.getByRole('complementary', { name: 'API reference' })).toBeVisible()
    await expectCleanPage(page, errors)
  })
})

test.describe('forms, as an admin', () => {
  test.use({ persona: 'team' })

  test('the empty forms list is clean, with the create dialog open too', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    const list = `/w/${world.workspace.id}/p/${world.project.id}/forms`
    await page.goto(list)
    await expect(page.getByRole('heading', { name: 'No forms yet' })).toBeVisible()
    await expect(page.getByRole('link', { name: 'Forms', exact: true })).toBeVisible()
    await expectCleanPage(page, errors)
    await page.goto(`${list}?new=1`)
    await expect(page.getByRole('dialog', { name: 'New form' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the forms list and every tab of a form page are clean', async ({ page, world, baseURL }) => {
    const errors = trackPageErrors(page)
    const form = await createForm(page.request, world, { name: 'Contact' })
    const mirror = await createFeed(page.request, world, { name: 'Contact mirror' })
    await mirrorForm(page.request, world, mirror.id, form.id)
    await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: 'Hello there' })
    const list = `/w/${world.workspace.id}/p/${world.project.id}/forms`
    await page.goto(list)
    await expect(page.getByRole('row', { name: /Contact.*Enabled/ })).toBeVisible()
    await expectCleanPage(page, errors)

    await page.goto(`${list}/${form.id}`)
    await expect(page.getByRole('heading', { name: 'Contact', level: 1 })).toBeVisible()
    await expect(page.getByRole('row', { name: /Hello there/ })).toBeVisible()
    await expectCleanPage(page, errors)
    await page.getByRole('row', { name: /Hello there/ }).getByRole('button').click()
    await expect(page.getByRole('complementary', { name: 'Submission details' })).toBeVisible()
    await expectCleanPage(page, errors)

    for (const tab of ['Fields', 'Embed', 'Settings', 'Scripts', 'Feed']) {
      await page.getByRole('tab', { name: tab }).click()
      await expect(page.getByRole('tab', { name: tab })).toHaveAttribute('aria-selected', 'true')
      await expect(page.getByRole('tabpanel', { name: tab })).toBeVisible()
      if (tab === 'Scripts') await expect(page.getByRole('article', { name: 'forms.pre_validate' })).toBeVisible()
      if (tab === 'Feed') await expect(page.getByRole('row', { name: /Contact mirror.*On/ })).toBeVisible()
      await expectCleanPage(page, errors)
    }
  })
})

test.describe('forms fields, settings and spam, as an admin', () => {
  test.use({ persona: 'team' })

  test('the fields builder, both bot modes and the spam view are clean', async ({ page, world, baseURL }) => {
    const errors = trackPageErrors(page)
    const form = await createForm(page.request, world, {
      name: 'Typed',
      fields: [
        { name: 'topic', kind: 'choice', options: ['Sales', 'Support'], multiple: true },
      ],
    })
    await postSubmission(baseURL!, form.public_key, { topic: 'Sales', _gotcha: 'x' })
    const at = `/w/${world.workspace.id}/p/${world.project.id}/forms/${form.id}`

    await page.goto(`${at}?tab=fields`)
    await expect(page.getByRole('group', { name: 'Field 1' })).toBeVisible()
    await expectCleanPage(page, errors)

    await page.goto(`${at}?tab=settings`)
    await expect(page.getByRole('radio', { name: /Honeypot/ })).toBeChecked()
    await expect(page.getByLabel('minimum fill time (seconds)')).toBeDisabled()
    await expectCleanPage(page, errors)
    await page.getByRole('radio', { name: /Challenge/ }).check()
    await expect(page.getByLabel('minimum fill time (seconds)')).toBeEnabled()
    await expectCleanPage(page, errors)

    await page.goto(at)
    await page.getByRole('tab', { name: /^Spam/ }).click()
    const row = page.getByRole('row', { name: /honeypot/ })
    await expect(row).toBeVisible()
    await expectCleanPage(page, errors)
    await row.getByRole('button').click()
    await expect(page.getByRole('button', { name: 'Not spam' })).toBeVisible()
    await expectCleanPage(page, errors)
  })
})

test.describe('forms list on a phone, as an admin', () => {
  test.use({ persona: 'team', viewport: { width: 390, height: 844 } })

  test('a stacked row names every value and leaves the action buttons bare', async ({ page, world, baseURL }) => {
    const form = await createForm(page.request, world, { name: 'Contact' })
    await postSubmission(baseURL!, form.public_key, { name: 'Ada', message: 'Hello there' })
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/forms`)
    const row = page.getByRole('row', { name: /Contact/ })
    await expect(row).toBeVisible()
    const prefixes = await row
      .getByRole('cell')
      .evaluateAll((cells) => cells.map((cell) => getComputedStyle(cell, '::before').content))
    expect(prefixes).toEqual(['none', '"State: "', '"Inbox: "', '"Spam: "', '"Last submission: "', '"Created: "'])


    await page.goto(`/w/${world.workspace.id}/projects`)
    const project = page.getByRole('row', { name: new RegExp(world.project.name) })
    await expect(project).toBeVisible()
    const actions = await project.getByRole('cell').last().evaluate((cell) => getComputedStyle(cell, '::before').content)
    expect(actions).toBe('none')
  })

  test('a form opened on its last tab shows that tab in the scrolled tab row', async ({ page, world }) => {
    const form = await createForm(page.request, world, { name: 'Contact' })
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/forms/${form.id}?tab=scripts.form`)
    const tab = page.getByRole('tab', { name: 'Scripts' })
    await expect(tab).toHaveAttribute('aria-selected', 'true')
    await expect(tab).toBeInViewport({ ratio: 1 })
  })
})

test.describe('feeds, as an admin', () => {
  test.use({ persona: 'team' })

  test('a refused delivery opens in the rejection panel without overflow', async ({ page, world, baseURL }) => {
    const errors = trackPageErrors(page)
    const feed = await createFeed(page.request, world, {
      name: 'Guarded',
      verifier: { preset: 'github', secrets: ['GITHUB_WEBHOOK_SECRET'] },
    })
    const refused = await fetch(`${baseURL}/in/${feed.ingest_url.split('/in/')[1]}`, {
      method: 'POST',
      headers: { 'x-github-event': 'push', 'content-type': 'application/json' },
      body: '{}',
    })
    expect(refused.status).toBe(401)
    await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds/${feed.id}?tab=rejections`)
    await page.getByRole('table', { name: 'Rejections' }).getByRole('row').nth(1).getByRole('button').click()
    await expect(page.getByRole('complementary', { name: 'Rejection details' })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the empty feeds list is clean, with the create dialog open too', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    const list = `/w/${world.workspace.id}/p/${world.project.id}/feeds`
    await page.goto(list)
    await expect(page.getByRole('heading', { name: 'No feeds yet' })).toBeVisible()
    await expect(page.getByRole('link', { name: 'Feeds', exact: true })).toBeVisible()
    await expectCleanPage(page, errors)
    await page.goto(`${list}?new=1`)
    await expect(page.getByRole('dialog', { name: 'New feed' })).toBeVisible()
    await expectCleanPage(page, errors)
    const dialog = page.getByRole('dialog', { name: 'New feed' })
    await dialog.getByLabel('Verifier').selectOption({ label: 'Discord' })
    await dialog.getByRole('button', { name: 'Add another secret' }).click()
    await expect(dialog.getByLabel('Secret 2', { exact: true })).toBeVisible()
    await expectCleanPage(page, errors)
  })

  test('the feeds list and every tab of a feed are clean', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    const feed = await createFeed(page.request, world, { name: 'Repo events' })
    const list = `/w/${world.workspace.id}/p/${world.project.id}/feeds`
    await page.goto(list)
    await expect(page.getByRole('link', { name: 'Repo events' })).toBeVisible()
    await expect(page.getByRole('row', { name: /Repo events.*None/ })).toBeVisible()
    await expectCleanPage(page, errors)

    await page.goto(`${list}/${feed.id}`)
    await expect(page.getByRole('heading', { name: 'Repo events' })).toBeVisible()
    await expect(page.getByRole('heading', { name: 'No events yet' })).toBeVisible()
    await expectCleanPage(page, errors)
    const form = await createForm(page.request, world, { name: 'Contact' })
    await mirrorForm(page.request, world, feed.id, form.id)
    for (const tab of ['Setup', 'Rejections', 'Consume', 'Settings', 'Scripts']) {
      await page.getByRole('tab', { name: tab }).click()
      await expect(page.getByRole('tabpanel', { name: tab })).toBeVisible()
      if (tab === 'Setup') await expect(page.getByRole('link', { name: form.id })).toBeVisible()
      if (tab === 'Scripts') await expect(page.getByRole('article', { name: 'feeds.verify' })).toBeVisible()
      await expectCleanPage(page, errors)
    }
  })
})
