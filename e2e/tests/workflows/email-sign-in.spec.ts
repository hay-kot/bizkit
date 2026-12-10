import { expectCleanPage, trackPageErrors } from '../../fixtures/clean-page'
import { expectNoMail, signInCode, signInLink, waitForMail } from '../../fixtures/mail'
import { expect, test } from '../../fixtures/test'
import type { Page } from '@playwright/test'

// No persona: the page stays signed out until a test signs it in.

async function askForKey(page: Page, address: string) {
  await page.goto('/sign-in')
  await page.getByLabel('Email').fill(address)
  await page.getByRole('button', { name: 'Email me a sign-in key' }).click()
  await expect(page.getByRole('heading', { name: 'Check your email' })).toBeVisible()
  await expect(page.getByText(address)).toBeVisible()
}

async function expectSignedIn(page: Page, address: string) {
  await expect(page.getByRole('heading', { name: 'Workspaces', level: 1 })).toBeVisible()
  await page.goto('/account')
  const email = page.getByRole('term').filter({ hasText: /^Email$/ }).locator('xpath=following-sibling::dd[1]')
  await expect(email).toHaveText(address)
}

test('a new address signs up with the link in the mail', async ({ page, request, namespace }) => {
  const address = `link-${namespace}@bizkit.test`
  await askForKey(page, address)

  const link = signInLink(await waitForMail(request, address))
  await page.goto(link.path)
  await expect(page.getByRole('heading', { name: 'Finish signing in' })).toBeVisible()
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()

  await expectSignedIn(page, address)
})

test('the code from the mail signs in on the sign-in page', async ({ page, request, namespace }) => {
  const address = `code-${namespace}@bizkit.test`
  await askForKey(page, address)

  const code = signInCode(await waitForMail(request, address))
  await page.getByLabel('8-character code').fill(code)
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()

  await expectSignedIn(page, address)
})

test('a wrong code says so and keeps the form', async ({ page, request, namespace }) => {
  const address = `wrong-${namespace}@bizkit.test`
  await askForKey(page, address)
  await waitForMail(request, address)

  await page.getByLabel('8-character code').fill('ZZZZ-ZZZZ')
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('That code is wrong or expired. Ask for a new key.')

  await page.getByRole('button', { name: 'Use a different email' }).click()
  await expect(page.getByLabel('Email')).toBeVisible()
})

test('an address that no policy admits looks the same and gets no mail', async ({ page, request, namespace }) => {
  const address = `${namespace}@denied.test`
  await askForKey(page, address)
  await expectNoMail(request, address)
})

test('a new address under a policy without sign-up gets no mail', async ({ page, request, namespace }) => {
  const address = `${namespace}@nosignup.test`
  await askForKey(page, address)
  await expectNoMail(request, address)
})

test('a link works once', async ({ page, request, namespace }) => {
  const address = `once-${namespace}@bizkit.test`
  await askForKey(page, address)
  const link = signInLink(await waitForMail(request, address))

  await page.goto(link.path)
  await page.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expectSignedIn(page, address)

  const again = await page.context().newPage()
  await again.goto(link.path)
  await again.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(again.getByRole('alert')).toContainText('This link is used, expired')
  await expect(again.getByRole('link', { name: 'Back to sign in' })).toHaveAttribute('href', '/sign-in')
})

test('a link in another browser is refused, and the code still works there', async ({
  page,
  visitor,
  request,
  namespace,
}) => {
  const address = `other-${namespace}@bizkit.test`
  await askForKey(page, address)
  const mail = await waitForMail(request, address)

  const elsewhere = await visitor()
  await elsewhere.goto(signInLink(mail).path)
  await elsewhere.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(elsewhere.getByRole('alert')).toContainText('opened in another browser')

  // The code needs no cookie. Asking for another key here would send a second mail.
  await elsewhere.goto('/sign-in')
  await elsewhere.getByLabel('Email').fill(address)
  await elsewhere.getByRole('button', { name: 'I already have a code' }).click()
  await expect(elsewhere.getByRole('heading', { name: 'Check your email' })).toBeVisible()
  await elsewhere.getByLabel('8-character code').fill(signInCode(mail))
  await elsewhere.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expectSignedIn(elsewhere, address)
})

test('the sign-in page offers Google and email and is clean', async ({ page, request, namespace }) => {
  const errors = trackPageErrors(page)
  await page.goto('/sign-in')
  await expect(page.getByRole('link', { name: 'Sign in with Google' })).toBeVisible()
  await expect(page.getByLabel('Email')).toBeVisible()
  await expect(page.getByRole('button', { name: 'Email me a sign-in key' })).toBeVisible()
  await expectCleanPage(page, errors)

  await askForKey(page, `clean-${namespace}@bizkit.test`)
  await expectCleanPage(page, errors)
})

test.describe('an invite link', () => {
  test.use({ persona: 'team', as: 'none' })

  test('offers the email form beside Google to a signed-out visitor', async ({ page, world }) => {
    const errors = trackPageErrors(page)
    await page.goto(new URL(world.invite.url).pathname)
    await expect(page.getByRole('link', { name: 'Sign in with Google to join' })).toBeVisible()
    await expect(page.getByLabel('Email')).toBeVisible()
    await expectCleanPage(page, errors)
  })
})
