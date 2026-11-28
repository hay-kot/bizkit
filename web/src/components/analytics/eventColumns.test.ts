import { describe, expect, it } from 'vitest'

import type { EventItem } from '@/queries/analytics'

import { eventTableColumns, eventUrl, eventsCsv, personLabel, propertyFilter } from './eventColumns'

const base: EventItem = {
  id: 7,
  ts: '2026-01-01T10:00:00Z',
  name: 'pageview',
  props: {},
  source: 'web',
}

describe('eventTableColumns', () => {
  it('keeps a fixed order with event first and time and the menu last', () => {
    const keys = eventTableColumns(['country', 'person']).map((c) => c.key)
    expect(keys).toEqual(['event', 'person', 'country', 'time', 'menu'])
  })

  it('lifts the columns with links or hover titles over the row', () => {
    const columns = eventTableColumns(['person', 'url', 'source'])
    const interactive = columns.filter((c) => c.interactive).map((c) => c.key)
    expect(interactive).toEqual(['person', 'url', 'time', 'menu'])
    expect(columns[0]).toMatchObject({ key: 'event', primary: true, interactive: false })
  })
})

describe('event fields', () => {
  it('builds a URL only with a host and a path', () => {
    expect(eventUrl({ ...base, host: 'x.test', path: '/pricing?a=1' })).toBe(
      'https://x.test/pricing?a=1',
    )
    expect(eventUrl({ ...base, path: '/pricing' })).toBeNull()
  })

  it('names a person by display, then user ID, else anonymous', () => {
    expect(personLabel({ ...base, display: 'ada@x.test', user_id: 'ada' })).toBe('ada@x.test')
    expect(personLabel({ ...base, user_id: 'ada' })).toBe('ada')
    expect(personLabel(base)).toBe('Anonymous')
  })

  it('exports every field with the props as JSON', () => {
    const csv = eventsCsv([
      { ...base, host: 'x.test', path: '/', user_id: 'ada', props: { plan: 'pro' } },
    ])
    const [header, row] = csv.trimEnd().split('\r\n')
    expect(header?.split(',')).toContain('props')
    expect(row).toBe(
      '7,2026-01-01T10:00:00Z,pageview,,ada,,https://x.test/,x.test,/,,web,,,,,"{""plan"":""pro""}"',
    )
  })
})

describe('propertyFilter', () => {
  it('joins a trimmed key and the value as typed', () => {
    expect(propertyFilter(' plan ', 'pro')).toBe('plan=pro')
    expect(propertyFilter('q', 'a=b')).toBe('q=a=b')
  })

  it('refuses an empty key, a key with = and an empty value', () => {
    expect(propertyFilter(' ', 'pro')).toBeNull()
    expect(propertyFilter('a=b', 'pro')).toBeNull()
    expect(propertyFilter('plan', '')).toBeNull()
  })
})
