import { flushPromises, mount } from '@vue/test-utils'
import { describe, expect, it, vi } from 'vitest'
import { h } from 'vue'
import { createMemoryHistory, createRouter } from 'vue-router'

import DataTable from './DataTable.vue'

type Row = { id: string; name: string }

const columns = [
  { key: 'name', label: 'Name' },
  { key: 'actions', label: 'Actions', hidden: true, interactive: true },
]
const rows: Row[] = [
  { id: '1', name: 'Site' },
  { id: '2', name: 'Shop' },
]
const slots = {
  'cell-name': ({ row }: { row: Row }) => h('b', row.name),
  'cell-actions': ({ row }: { row: Row }) =>
    h('button', { type: 'button', class: 'delete', 'aria-label': `Delete ${row.name}` }),
}

async function withRouter() {
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [{ path: '/:any(.*)*', component: { template: '<div />' } }],
  })
  await router.push('/list')
  return router
}

describe('DataTable', () => {
  it('renders rows through cell slots', () => {
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id },
      slots,
    })
    expect(wrapper.find('tbody b').text()).toBe('Site')
    expect(wrapper.find('th .sr-only').text()).toBe('Actions')
  })

  it('shows the empty state', () => {
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows: [], rowKey: (r) => r.id, empty: { title: 'Nothing here' } },
    })
    expect(wrapper.text()).toContain('Nothing here')
    expect(wrapper.find('table').exists()).toBe(false)
  })

  it('gives plain rows no link, pointer or hover', () => {
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id },
      slots,
    })
    expect(wrapper.find('tbody a').exists()).toBe(false)
    const row = wrapper.find('tbody tr')
    expect(row.classes()).not.toContain('cursor-pointer')
    expect(row.classes()).not.toContain('hover:bg-base-200')
  })

  it('renders one real link per row in the primary cell, stretched over the row', async () => {
    const router = await withRouter()
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, rowTo: (r) => `/items/${r.id}` },
      slots,
      global: { plugins: [router] },
    })
    const tr = wrapper.findAll('tbody tr')
    expect(tr).toHaveLength(2)
    for (const [i, row] of tr.entries()) {
      const links = row.findAll('a')
      expect(links).toHaveLength(1)
      expect(links[0]!.attributes('href')).toBe(`/items/${rows[i]!.id}`)
      expect(links[0]!.text()).toBe(rows[i]!.name)
      // The hit area: the link's ::after fills the positioned row.
      expect(links[0]!.classes()).toEqual(
        expect.arrayContaining(['after:absolute', 'after:inset-0', 'text-primary']),
      )
      expect(links[0]!.classes()).not.toContain('link-hover')
      expect(row.classes()).toEqual(
        expect.arrayContaining(['relative', 'cursor-pointer', 'hover:bg-base-200']),
      )
      expect(row.attributes('role')).toBeUndefined()
      expect(row.attributes('tabindex')).toBeUndefined()
    }

    await wrapper.find('tbody a').trigger('click')
    await flushPromises()
    expect(router.currentRoute.value.fullPath).toBe('/items/1')
  })

  it('lifts interactive cells above the hit area, and their buttons do not navigate', async () => {
    const router = await withRouter()
    const onDelete = vi.fn()
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, rowTo: (r) => `/items/${r.id}` },
      slots: {
        ...slots,
        'cell-actions': () => h('button', { type: 'button', class: 'delete', onClick: onDelete }),
      },
      global: { plugins: [router] },
    })
    const actionCell = wrapper.findAll('tbody tr')[0]!.findAll('td')[1]!
    expect(actionCell.classes()).toContain('relative')
    expect(actionCell.find('a').exists()).toBe(false)

    await actionCell.find('button.delete').trigger('click')
    await flushPromises()
    expect(onDelete).toHaveBeenCalledOnce()
    expect(router.currentRoute.value.fullPath).toBe('/list')
  })

  it('leaves a row plain when rowTo returns undefined', async () => {
    const router = await withRouter()
    const wrapper = mount(DataTable<Row>, {
      props: {
        columns,
        rows,
        rowKey: (r) => r.id,
        rowTo: (r) => (r.id === '1' ? '/items/1' : undefined),
      },
      slots,
      global: { plugins: [router] },
    })
    const [first, second] = wrapper.findAll('tbody tr')
    expect(first!.find('a').exists()).toBe(true)
    expect(second!.find('a').exists()).toBe(false)
    expect(second!.classes()).not.toContain('cursor-pointer')
  })

  it('renders a button in the primary cell and fires row-click', async () => {
    const onRowClick = vi.fn()
    const wrapper = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, onRowClick },
      slots,
    })
    const row = wrapper.findAll('tbody tr')[1]!
    const target = row.findAll('td')[0]!.find('button')
    expect(target.attributes('type')).toBe('button')
    expect(target.classes()).toEqual(expect.arrayContaining(['after:absolute', 'after:inset-0']))
    expect(row.classes()).toContain('cursor-pointer')

    await target.trigger('click')
    expect(onRowClick).toHaveBeenCalledWith(rows[1])

    await row.find('button.delete').trigger('click')
    expect(onRowClick).toHaveBeenCalledOnce()
  })

  it('puts the target in the column marked primary', async () => {
    const router = await withRouter()
    const wrapper = mount(DataTable<Row>, {
      props: {
        columns: [
          { key: 'actions', label: 'Actions' },
          { key: 'name', label: 'Name', primary: true },
        ],
        rows,
        rowKey: (r) => r.id,
        rowTo: (r) => `/items/${r.id}`,
      },
      slots,
      global: { plugins: [router] },
    })
    const cells = wrapper.findAll('tbody tr')[0]!.findAll('td')
    expect(cells[0]!.find('a').exists()).toBe(false)
    expect(cells[1]!.find('a').text()).toBe('Site')
  })

  it('skips hidden and interactive columns when it picks the primary column', async () => {
    const router = await withRouter()
    const wrapper = mount(DataTable<Row>, {
      props: {
        columns: [
          { key: 'actions', label: 'Actions', hidden: true },
          { key: 'slug', label: 'Slug', interactive: true },
          { key: 'name', label: 'Name' },
        ],
        rows,
        rowKey: (r) => r.id,
        rowTo: (r) => `/items/${r.id}`,
      },
      slots: { ...slots, 'cell-slug': ({ row }: { row: Row }) => h('code', row.id) },
      global: { plugins: [router] },
    })
    const cells = wrapper.findAll('tbody tr')[0]!.findAll('td')
    expect(cells[2]!.find('a').text()).toBe('Site')
    expect(wrapper.findAll('tbody a')).toHaveLength(2)
  })

  it('warns when the primary column comes after an interactive one', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const router = await withRouter()
    mount(DataTable<Row>, {
      props: {
        columns: [
          { key: 'actions', label: 'Actions', interactive: true },
          { key: 'name', label: 'Name', primary: true },
        ],
        rows,
        rowKey: (r) => r.id,
        rowTo: (r) => `/items/${r.id}`,
      },
      slots,
      global: { plugins: [router] },
    })
    expect(warn).toHaveBeenCalledOnce()
    expect(warn.mock.calls[0]![0]).toContain('"name"')

    warn.mockClear()
    mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, rowTo: (r) => `/items/${r.id}` },
      slots,
      global: { plugins: [router] },
    })
    expect(warn).not.toHaveBeenCalled()
    warn.mockRestore()
  })

  it('puts the row title on the link, the one element the pointer reaches', async () => {
    const router = await withRouter()
    const wrapper = mount(DataTable<Row>, {
      props: {
        columns,
        rows,
        rowKey: (r) => r.id,
        rowTo: (r) => `/items/${r.id}`,
        rowTitle: (r) => `Opened ${r.name}`,
      },
      slots,
      global: { plugins: [router] },
    })
    expect(wrapper.find('tbody a').attributes('title')).toBe('Opened Site')

    const clicks = mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, onRowClick: () => {}, rowTitle: () => 'When' },
      slots,
    })
    expect(clicks.find('tbody td button').attributes('title')).toBe('When')
  })

  it('calls rowTo once per row', async () => {
    const router = await withRouter()
    const rowTo = vi.fn((r: Row) => `/items/${r.id}`)
    mount(DataTable<Row>, {
      props: { columns, rows, rowKey: (r) => r.id, rowTo },
      slots,
      global: { plugins: [router] },
    })
    expect(rowTo).toHaveBeenCalledTimes(rows.length)
  })

  describe('expandable rows', () => {
    const expanded = {
      ...slots,
      expanded: ({ row }: { row: Row }) => h('p', { class: 'detail' }, `About ${row.name}`),
    }

    it('adds a toggle column only with an expanded slot', () => {
      const plain = mount(DataTable<Row>, { props: { columns, rows, rowKey: (r) => r.id }, slots })
      expect(plain.find('[aria-expanded]').exists()).toBe(false)
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id },
        slots: expanded,
      })
      expect(wrapper.findAll('button[aria-expanded="false"]')).toHaveLength(2)
      expect(wrapper.findAll('thead th')).toHaveLength(3)
    })

    it('opens a full-width row under the toggled one and keeps others open', async () => {
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id },
        slots: expanded,
      })
      const toggles = wrapper.findAll('button[aria-label="Show details"]')
      await toggles[0]?.trigger('click')
      await toggles[1]?.trigger('click')
      const details = wrapper.findAll('.detail')
      expect(details.map((d) => d.text())).toEqual(['About Site', 'About Shop'])
      const first = wrapper.find('button[aria-expanded]')
      expect(first.attributes('aria-expanded')).toBe('true')
      const detailRow = wrapper.find(`#${CSS.escape(first.attributes('aria-controls') ?? '')}`)
      expect(detailRow.find('td').attributes('colspan')).toBe('3')
      await first.trigger('click')
      expect(wrapper.findAll('.detail').map((d) => d.text())).toEqual(['About Shop'])
    })

    it('expands a row from its primary cell when nothing else handles the click', async () => {
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id },
        slots: expanded,
      })
      await wrapper.find('tbody tr td:nth-child(2) button').trigger('click')
      expect(wrapper.find('.detail').text()).toBe('About Site')
    })

    it('leaves a row click to the caller when there is one', async () => {
      const onRowClick = vi.fn()
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id, onRowClick },
        slots: expanded,
      })
      await wrapper.find('tbody tr td:nth-child(2) button').trigger('click')
      expect(onRowClick).toHaveBeenCalledWith(rows[0])
      expect(wrapper.find('.detail').exists()).toBe(false)
    })

    it('points aria-controls only at a detail row that exists', async () => {
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id },
        slots: expanded,
      })
      const toggle = wrapper.find('button[aria-expanded]')
      expect(toggle.attributes('aria-controls')).toBeUndefined()
      await toggle.trigger('click')
      const id = toggle.attributes('aria-controls') ?? ''
      expect(wrapper.find(`#${CSS.escape(id)}`).exists()).toBe(true)
    })

    it('closes rows that leave and keeps rows that stay', async () => {
      const wrapper = mount(DataTable<Row>, {
        props: { columns, rows, rowKey: (r) => r.id },
        slots: expanded,
      })
      for (const toggle of wrapper.findAll('button[aria-expanded]')) await toggle.trigger('click')
      await wrapper.setProps({ rows: [rows[1]!] })
      await wrapper.setProps({ rows })
      expect(wrapper.findAll('.detail').map((d) => d.text())).toEqual(['About Shop'])
    })
  })
})
