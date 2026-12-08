import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('a new user opens an invite link, signs in, accepts and sees the workspace', async ({
  visitor,
  world,
  namespace,
}) => {
  const guest = await visitor()
  await guest.goto(new URL(world.invite.url).pathname)
  await expect(guest.getByText(world.workspace.name)).toBeVisible()

  await guest.getByRole('link', { name: 'Sign in with Google to join' }).click()
  await guest.getByLabel('Email').fill(`guest-${namespace}@bizkit.test`)
  await guest.getByRole('button', { name: 'Sign in' }).click()

  await expect(guest).toHaveURL(new URL(world.invite.url).pathname)
  await guest.getByRole('button', { name: 'Accept invitation' }).click()
  await expect(guest).toHaveURL(`/w/${world.workspace.id}/projects`)
  await expect(guest.getByRole('link', { name: world.project.name })).toBeVisible()
})

test('a revoked invite link says it no longer works', async ({ page, visitor, world }) => {
  await page.goto(`/w/${world.workspace.id}/settings?tab=invites`)
  await page.getByRole('button', { name: /^Revoke the member invite/ }).click()
  await page.getByRole('dialog').getByRole('button', { name: 'Revoke invite' }).click()
  await expect(page.getByRole('row', { name: /Revoked/ })).toBeVisible()

  const late = await visitor()
  await late.goto(new URL(world.invite.url).pathname)
  await expect(late.getByRole('alert')).toContainText("This invite link doesn't work")
})
