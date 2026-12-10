import { type APIRequestContext, expect } from '@playwright/test'

export type Mail = { to: string; subject: string; text: string }

/** What a `test-hooks` build's test sink holds for `address`, oldest first. */
export async function mails(request: APIRequestContext, address: string): Promise<Mail[]> {
  const response = await request.get(`/__test/mail/${encodeURIComponent(address)}`)
  expect(response.ok(), `reading the mailbox of ${address}`).toBe(true)
  const body = (await response.json()) as { mails: Mail[] }
  return body.mails
}

/**
 * Waits until `address` has `count` mails and returns the newest. The server
 * sends mail off the request path, so it can arrive after the page answered.
 */
export async function waitForMail(request: APIRequestContext, address: string, count = 1): Promise<Mail> {
  await expect.poll(async () => (await mails(request, address)).length, { message: `mails for ${address}` }).toBeGreaterThanOrEqual(count)
  const all = await mails(request, address)
  return all[all.length - 1]!
}

/**
 * Waits `window` ms, then checks that `address` has no mail. Mail is sent off
 * the request path, so a check that runs at once would pass before it arrives.
 */
export async function expectNoMail(request: APIRequestContext, address: string, window = 2000) {
  await new Promise((resolve) => setTimeout(resolve, window))
  expect(await mails(request, address), `no mail for ${address}`).toEqual([])
}

/** The sign-in link in a mail, as a path and query the page can open, and its token. */
export function signInLink(mail: Mail): { path: string; token: string } {
  const match = /https?:\/\/\S+\/sign-in\/email\?token=([^\s&]+)/.exec(mail.text)
  expect(match, `a sign-in link in:\n${mail.text}`).not.toBeNull()
  const url = new URL(match![0])
  return { path: url.pathname + url.search, token: match![1]! }
}

/** The XXXX-XXXX code in a mail. */
export function signInCode(mail: Mail): string {
  const match = /\b[A-Z0-9]{4}-[A-Z0-9]{4}\b/.exec(mail.text)
  expect(match, `a sign-in code in:\n${mail.text}`).not.toBeNull()
  return match![0]
}
