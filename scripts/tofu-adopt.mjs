// Prints OpenTofu import blocks for demo rows that exist before dev/tofu
// manages them (a stack seeded by the Rust seed, or by an older dev/tofu).
// Names match dev/tofu/main.tf. Reads BIZKIT_ENDPOINT, BIZKIT_API_KEY,
// BIZKIT_WORKSPACE_ID and TOFU_MANAGED (the `tofu state list` output, whose
// addresses it skips).
import { readFileSync } from 'node:fs'

const { BIZKIT_ENDPOINT: endpoint, BIZKIT_API_KEY: key, BIZKIT_WORKSPACE_ID: ws } = process.env
const managed = new Set((process.env.TOFU_MANAGED ?? '').split('\n').filter(Boolean))
const config = readFileSync(new URL('../dev/tofu/main.tf', import.meta.url), 'utf8')

// Whether main.tf still declares the address, so a row whose resource
// left the config (a site can't be deleted) gets no import block, which
// would fail the apply. A for_each key counts when main.tf quotes it.
function declared(to) {
  const [, type, name, key] = to.match(/^(\w+)\.(\w+)(?:\["(.+)"\])?$/) ?? []
  return config.includes(`resource "${type}" "${name}"`) && (!key || config.includes(`"${key}"`))
}

// The answer's body, or null for a 404 when `missingOk` (a project
// without an analytics site). Any other failure throws, so a wrong path
// never reads as "no rows" and makes duplicates.
async function fetchJson(path, missingOk = false) {
  const res = await fetch(`${endpoint}/api/v1/workspaces/${ws}${path}`, {
    headers: { authorization: `Bearer ${key}` },
  })
  if (missingOk && res.status === 404) return null
  if (!res.ok) throw new Error(`GET ${path}: ${res.status} ${await res.text()}`)
  return res.json()
}

async function get(path) {
  return (await fetchJson(path)).items
}

const blocks = []
const adopt = (to, id) => {
  if (!managed.has(to) && declared(to)) blocks.push(`import {\n  to = ${to}\n  id = "${id}"\n}\n`)
}

const projects = await get('/projects?limit=500')
for (const slug of ['website', 'docs', 'bizkit']) {
  const project = projects.find((p) => p.slug === slug)
  if (project) adopt(`bizkit_project.this["${slug}"]`, project.id)
}

const website = projects.find((p) => p.slug === 'website')
if (website) {
  const q = `?project_id=${website.id}`
  const byName = (items, name) => items.find((item) => item.name === name)
  const forms = await get(`/forms${q}`)
  const endpoints = await get(`/webhooks${q}`)
  const lists = await get(`/mailing/lists${q}`)
  for (const [to, row] of [
    ['bizkit_form.contact', byName(forms, 'Contact')],
    ['bizkit_form.newsletter', byName(forms, 'Newsletter')],
    ['bizkit_webhook_endpoint.stripe', byName(endpoints, 'Stripe')],
    ['bizkit_webhook_endpoint.github', byName(endpoints, 'GitHub')],
    ['bizkit_mailing_list.newsletter', byName(lists, 'Newsletter')],
    ['bizkit_mailing_list.updates', byName(lists, 'Product updates')],
  ]) {
    if (row) adopt(to, row.id)
  }

  const newsletter = byName(lists, 'Newsletter')
  if (newsletter) {
    const sequences = await get(`/mailing/sequences?list_id=${newsletter.id}`)
    const welcome = byName(sequences, 'Welcome series')
    if (welcome) adopt('bizkit_mailing_sequence.welcome', welcome.id)
  }

  // Script names by the keys dev/tofu/main.tf gives them.
  const scripts = await get(`/extensions/scripts${q}`)
  for (const [key, name] of Object.entries({
    post_to_discord: 'Post to Discord',
    block_casino_spam: 'Block casino spam',
    email_new_leads: 'Email new leads',
    log_stripe_events: 'Log Stripe events',
    welcome_new_signups: 'Welcome new signups',
  })) {
    const row = byName(scripts, name)
    if (row) adopt(`bizkit_extension_script.this["${key}"]`, row.id)
  }
}

// Features always exist: a workspace with no row has every feature on.
adopt('bizkit_workspace_features.this', ws)

// Analytics, with the names dev/tofu/main.tf gives its insights and
// dashboards per project.
const analytics = {
  website: {
    goals: { signup: 'Signup', pricing: 'Viewed pricing' },
    funnels: { signup: 'Signup', onboarding: 'Onboarding' },
    insights: {
      token_holders: 'Token holders',
      share_opening: 'Share opening projects',
      opened_per_user: 'Projects opened per user',
      signups_by_plan: 'Signups by plan',
      growth: 'Weekly growth',
      onboarding_funnel: 'Onboarding funnel',
      weekly_retention: 'Weekly retention',
    },
    dashboard: 'API adoption',
  },
  docs: {},
  bizkit: {
    insights: {
      key_holders: 'API key holders',
      share_creating_keys: 'Share creating API keys',
      sign_ins: 'Sign-ins',
    },
    dashboard: 'bizkit usage',
  },
}
for (const [slug, want] of Object.entries(analytics)) {
  const project = projects.find((p) => p.slug === slug)
  if (!project || !(await fetchJson(`/analytics/site?project_id=${project.id}`, true))) continue
  adopt(`bizkit_analytics_site.${slug}`, project.id)
  const q = `?project_id=${project.id}`
  const byName = (items, name) => items.find((item) => item.name === name)
  const goals = await get(`/analytics/goals${q}`)
  for (const [key, name] of Object.entries(want.goals ?? {})) {
    const row = byName(goals, name)
    if (row) adopt(`bizkit_analytics_goal.${key}`, `${project.id}/${row.id}`)
  }
  const funnels = await get(`/analytics/funnels${q}`)
  for (const [key, name] of Object.entries(want.funnels ?? {})) {
    const row = byName(funnels, name)
    if (row) adopt(`bizkit_analytics_funnel.${key}`, row.id)
  }
  const insights = await get(`/analytics/insights${q}`)
  for (const [key, name] of Object.entries(want.insights ?? {})) {
    const row = byName(insights, name)
    if (row) adopt(`bizkit_analytics_insight.this["${slug}/${key}"]`, row.id)
  }
  const dashboard = want.dashboard && byName(await get(`/analytics/dashboards${q}`), want.dashboard)
  if (dashboard) adopt(`bizkit_analytics_dashboard.this["${slug}"]`, dashboard.id)
}

process.stdout.write(blocks.join('\n'))
