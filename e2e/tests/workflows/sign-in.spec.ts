import { expect, test } from '../../fixtures/test'
import { signInAs } from '../../fixtures/sign-in'

test('an allowed email signs in and lands on the home page', async ({ page, namespace }) => {
  await signInAs(page, `someone-${namespace}@bizkit.test`)
  await expect(page.getByRole('heading', { name: 'Workspaces', level: 1 })).toBeVisible()
  await expect(page.getByRole('heading', { name: 'You have no workspaces yet' })).toBeVisible()
})

test('someone@gmail.com has no hosted domain and is refused', async ({ page, namespace }) => {
  await page.goto(`/auth/google/start?login_hint=${encodeURIComponent(`someone-${namespace}@gmail.com`)}`)
  await expect(page).toHaveURL('/sign-in?error=not_allowed')
  await expect(page.getByRole('alert')).toContainText("That Google account can't sign in here.")
})

test('an email from another domain is refused', async ({ page, namespace }) => {
  await page.goto(`/auth/google/start?login_hint=${encodeURIComponent(`someone-${namespace}@other.example`)}`)
  await expect(page).toHaveURL('/sign-in?error=not_allowed')
  await expect(page.getByRole('alert')).toContainText("That Google account can't sign in here.")
})

test('signing out returns to the sign-in page', async ({ page, namespace }) => {
  await signInAs(page, `leaver-${namespace}@bizkit.test`)
  await page.getByRole('button', { name: new RegExp(namespace) }).click()
  await page.getByRole('menuitem', { name: 'Sign out' }).click()
  await expect(page).toHaveURL(/\/sign-in/)
})
