import { type BrowserContext, type Page, test as base } from '@playwright/test'

import { newNamespace, type PersonaName, seedPersona, type World } from './personas'
import { signInAs } from './sign-in'

type Options = {
  /** The persona to seed for this test; none by default. */
  persona: PersonaName | undefined
  /** Who the page signs in as when there is a persona; `none` leaves it signed out. */
  as: 'admin' | 'member' | 'none'
}

type Fixtures = {
  /** The seeded rows. Needs `test.use({ persona })`. */
  world: World
  /** A unique namespace for emails and slugs this test makes up. */
  namespace: string
  /** A new page in its own signed-out context, as a visitor with an address of its own. */
  visitor(): Promise<Page>
  /** A new page in its own context, signed in as `email`. */
  signInAs(email: string): Promise<Page>
}

type Internal = { seeded: World | undefined }

let clients = 0

/**
 * An address no other client of the run has. The server counts sign-in and
 * invite attempts per client, and trusts X-Forwarded-For from loopback in the
 * e2e config, so each browser context claims its own.
 */
function nextClientIp(workerIndex: number): string {
  clients += 1
  return `10.${workerIndex % 250}.${(clients >> 8) & 255}.${clients & 255}`
}

export const test = base.extend<Options & Fixtures & Internal>({
  persona: [undefined, { option: true }],
  as: ['admin', { option: true }],

  extraHTTPHeaders: async ({}, use, testInfo) => {
    await use({ 'X-Forwarded-For': nextClientIp(testInfo.workerIndex) })
  },

  namespace: async ({}, use, testInfo) => {
    await use(newNamespace(testInfo.workerIndex, testInfo.retry))
  },

  seeded: async ({ persona, namespace }, use) => {
    await use(persona ? await seedPersona(persona, namespace) : undefined)
  },

  world: async ({ seeded }, use) => {
    if (!seeded) throw new Error("this test has no persona; call test.use({ persona: 'team' })")
    await use(seeded)
  },

  page: async ({ page, seeded, as }, use) => {
    if (seeded && as !== 'none') await signInAs(page, seeded[as].email)
    await use(page)
  },

  visitor: async ({ browser, baseURL }, use, testInfo) => {
    const contexts: BrowserContext[] = []
    await use(async () => {
      const context = await browser.newContext({
        baseURL,
        extraHTTPHeaders: { 'X-Forwarded-For': nextClientIp(testInfo.workerIndex) },
      })
      contexts.push(context)
      return context.newPage()
    })
    await Promise.all(contexts.map((context) => context.close()))
  },

  signInAs: async ({ visitor }, use) => {
    await use(async (email) => {
      const page = await visitor()
      await signInAs(page, email)
      return page
    })
  },
})

export { expect } from '@playwright/test'
