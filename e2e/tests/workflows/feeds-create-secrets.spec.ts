import { putSecret } from '../../fixtures/scripts'
import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test("the create dialog starts each provider with its own secret, never another provider's", async ({ page, world }) => {
  await putSecret(page.request, world, 'GITHUB_WEBHOOK_SECRET', 'gh-value')
  await putSecret(page.request, world, 'STRIPE_WEBHOOK_SECRET', 'whsec_value')
  await page.goto(`/w/${world.workspace.id}/p/${world.project.id}/feeds?new=1`)
  const dialog = page.getByRole('dialog', { name: 'New feed' })
  const first = dialog.getByLabel('Secret 1', { exact: true })
  await expect(dialog.getByLabel('Verifier')).toHaveValue('github')
  await expect(first).toHaveValue('GITHUB_WEBHOOK_SECRET')

  await dialog.getByLabel('Verifier').selectOption({ label: 'Stripe' })
  await expect(first).toHaveValue('STRIPE_WEBHOOK_SECRET')

  await dialog.getByLabel('Verifier').selectOption({ label: 'Slack' })
  await expect(first).toHaveValue('')
  await expect(first).toHaveAttribute('placeholder', 'SLACK_SIGNING_SECRET')

  await first.fill('MY_SLACK_KEY')
  await dialog.getByLabel('Verifier').selectOption({ label: 'Stripe' })
  await expect(first).toHaveValue('MY_SLACK_KEY')
})
