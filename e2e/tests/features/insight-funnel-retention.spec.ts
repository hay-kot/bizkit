import { expect, test } from '../../fixtures/test'

test.use({ persona: 'team' })

test('build funnel and retention insights, and add a funnel to a dashboard', async ({
  page,
  playwright,
  world,
  baseURL,
}) => {
  const workspace = world.workspaces.main!.id
  const project = world.projects.site!.id
  const base = `/api/v1/workspaces/${workspace}/analytics`
  const api = await playwright.request.newContext({
    baseURL,
    extraHTTPHeaders: { authorization: `Bearer ${world.api_keys.full!.token}` },
  })
  try {
    expect((await api.post(`${base}/site`, { data: { project_id: project } })).status()).toBe(201)
    // Two people view pricing and one of them signs up; a third signs up
    // without the page, so the funnel has two entries and one finish.
    const events = [
      { name: 'pageview', user_id: 'ada', url: 'https://x.test/pricing' },
      { name: 'signup', user_id: 'ada' },
      { name: 'pageview', user_id: 'bob', url: 'https://x.test/pricing' },
      { name: 'signup', user_id: 'cy' },
    ]
    expect((await api.post(`${base}/events`, { data: { project_id: project, events } })).status()).toBe(200)
    const hasEvents = async () => {
      const site = (await (await api.get(`${base}/site?project_id=${project}`)).json()) as { has_events: boolean }
      return site.has_events
    }
    await expect.poll(hasEvents).toBe(true)

    await page.goto(`/w/${workspace}/p/${project}/analytics/insights/new`)
    const builder = page.getByRole('region', { name: 'Query builder' })
    const result = page.getByRole('region', { name: 'Result' })
    const type = builder.getByRole('radiogroup', { name: 'Type' })

    // A funnel: the first step starts as a page, the second needs an event.
    await type.getByRole('radio', { name: 'Funnel' }).click()
    await expect(builder.getByRole('combobox', { name: 'Breakdown' })).toBeHidden()
    await builder.getByRole('textbox', { name: 'Step 1 path' }).fill('/pricing')
    await expect(result.getByText('Step 2 needs an event name.')).toBeVisible()
    await builder.getByRole('combobox', { name: 'Step 2 event name' }).click()
    await page.getByRole('option', { name: /^signup/ }).click()
    await expect(result.getByText('2 entered')).toBeVisible()
    await expect(result.getByRole('figure', { name: /2 people entered, 1 finished/ })).toBeVisible()
    await expect(result.getByRole('link')).toHaveCount(0)
    await expect(result.getByRole('radiogroup', { name: 'Show as' })).toBeHidden()

    // Code shows the funnel as JSON, and the builder reads it back.
    const modes = page.getByRole('radiogroup', { name: 'Query editor' })
    await modes.getByRole('radio', { name: 'Code' }).click()
    const code = page.getByRole('region', { name: 'Query JSON' })
    await expect(code).toContainText('"kind": "funnel"')
    await expect(code).toContainText('"window_days": 7')
    await modes.getByRole('radio', { name: 'Builder' }).click()
    await expect(builder.getByRole('textbox', { name: 'Step 1 path' })).toHaveValue('/pricing')
    await expect(result.getByText('2 entered')).toBeVisible()

    await page.getByRole('button', { name: 'Save insight' }).click()
    const save = page.getByRole('dialog', { name: 'Save insight' })
    await expect(save.getByLabel('Name')).toHaveValue('Funnel')
    await save.getByLabel('Name').fill('Pricing to signup')
    await save.getByRole('button', { name: 'Save insight' }).click()
    await expect(page.getByRole('heading', { name: 'Pricing to signup' })).toBeVisible()

    // Retention over any event: all three people are in this week's cohort.
    await page.goto(`/w/${workspace}/p/${project}/analytics/insights/new`)
    await type.getByRole('radio', { name: 'Retention' }).click()
    await expect(builder.getByRole('combobox', { name: 'Return event' })).toHaveAttribute('placeholder', 'Any event')
    await expect(result.getByText('1 cohort')).toBeVisible()
    await expect(result.getByRole('row', { name: /All cohorts/ })).toContainText('3')
    await page.getByRole('button', { name: 'Save insight' }).click()
    await expect(save.getByLabel('Name')).toHaveValue('Retention')
    await save.getByRole('button', { name: 'Save insight' }).click()
    await expect(page.getByRole('heading', { name: 'Retention', level: 1 })).toBeVisible()

    const insights = (await (await api.get(`${base}/insights?project_id=${project}`)).json()) as {
      items: { name: string; query: unknown }[]
    }
    expect(insights.items.find((i) => i.name === 'Pricing to signup')?.query).toEqual({
      kind: 'funnel',
      steps: [
        { kind: 'page', match: '/pricing' },
        { kind: 'event', match: 'signup' },
      ],
      window_days: 7,
    })
    expect(insights.items.find((i) => i.name === 'Retention')?.query).toEqual({ kind: 'retention' })

    // A saved funnel goes to a new dashboard as a funnel insight tile.
    const created = await api.post(`${base}/funnels`, {
      data: {
        project_id: project,
        name: 'Signup',
        steps: [
          { kind: 'page', match: '/pricing' },
          { kind: 'event', match: 'signup' },
        ],
      },
    })
    expect(created.status()).toBe(201)
    const funnel = (await created.json()) as { id: string }
    await page.goto(`/w/${workspace}/p/${project}/analytics/funnels/${funnel.id}`)
    await page.getByRole('button', { name: 'Add to dashboard' }).click()
    const pin = page.getByRole('dialog', { name: 'Add to dashboard' })
    await pin.getByRole('combobox', { name: 'Dashboard' }).click()
    await page.getByRole('option', { name: 'New dashboard' }).click()
    await pin.getByLabel('New dashboard name').fill('Conversion')
    await pin.getByRole('button', { name: 'Add to dashboard' }).click()
    await expect(page.getByRole('heading', { name: 'Conversion' })).toBeVisible()
    const tile = page.getByRole('region', { name: 'Signup', exact: true })
    await expect(tile.getByRole('figure', { name: /2 people entered, 1 finished/ })).toBeVisible()
  } finally {
    await api.dispose()
  }
})
