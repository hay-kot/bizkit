import AxeBuilder from '@axe-core/playwright'
import { expect, type Page } from '@playwright/test'

const WIDTHS = [1440, 390]

/** Collects uncaught page errors; call before navigating. */
export function trackPageErrors(page: Page): Error[] {
  const errors: Error[] = []
  page.on('pageerror', (error) => errors.push(error))
  return errors
}

/**
 * Checks the current page at desktop and phone widths: no horizontal
 * overflow, no uncaught errors, and no WCAG A/AA violations. `exclude`
 * names elements axe skips, such as a sandboxed iframe it can't run in.
 */
export async function expectCleanPage(page: Page, errors: Error[], { exclude = [] as string[] } = {}) {
  const original = page.viewportSize()
  for (const width of WIDTHS) {
    await page.setViewportSize({ width, height: 900 })
    // Popovers placed from script (Select, TimeRangePicker) move on the
    // resize event's next render, so measure after two frames.
    await page.evaluate(() => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))))
    // Axe takes the colour behind text that sits below the fold as the page's default white, so a long page is
    // measured in a viewport as tall as the page.
    const height = await page.evaluate(() => Math.max(900, document.documentElement.scrollHeight))
    if (height > 900) await page.setViewportSize({ width, height })
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth)
    expect(overflow, `horizontal overflow at ${width}px`).toBeLessThanOrEqual(0)
    const axe = new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    for (const selector of exclude) axe.exclude(selector)
    const results = await axe.analyze()
    const violations = results.violations.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(' ')).join(', ')})`)
    expect(violations, `axe violations at ${width}px`).toEqual([])
  }
  if (original) await page.setViewportSize(original)
  expect(errors.map((e) => e.message), 'uncaught page errors').toEqual([])
}
