import type { Page } from '@playwright/test'

/**
 * Signs `page` in through the server's real Google flow, which a `test-hooks`
 * build points at its fake issuer. With `login_hint` the issuer approves at
 * once, so the page lands on `next` signed in.
 */
export async function signInAs(page: Page, email: string, next = '/') {
  const start = `/auth/google/start?login_hint=${encodeURIComponent(email)}&next=${encodeURIComponent(next)}`
  await page.goto(start)
  await page.waitForURL((url) => url.pathname + url.search === next)
}
