<script setup lang="ts">
import { useElementSize } from '@vueuse/core'
import { computed, ref, useId, watch } from 'vue'

import {
  barPath,
  type Coord,
  monotoneSegments,
  niceRange,
  pathBetween,
  spreadIndexes,
} from '@/lib/chart'
import { formatCompactNumber, formatNumber } from '@/lib/format'

export interface ChartPoint {
  /** The bucket's start, as the API gives it. */
  t: string
  /** What the axis and the tooltip show for the bucket. */
  label: string
  /** One value per series, in series order. */
  values: number[]
}

export interface ChartSeries {
  /** Stable identity for keys and the legend's hidden state; defaults to `name`. */
  key?: string
  name: string
  /**
   * `primary` is a solid line in the next chart color, with an area when it
   * is the only one; `muted` a faint dashed line; `other` and `unset` are
   * solid grays for a breakdown's "Other" and "(not set)". `negative` is
   * the error color, for a stacked series of values below zero.
   */
  tone: 'primary' | 'muted' | 'other' | 'unset' | 'negative'
  /** Written after each value in the tooltip, badges and table, such as `%`. */
  unit?: string
}

/**
 * A chart over time, drawn as SVG: smooth lines, bars for the first series
 * with value badges when they fit, or `stacked` bars of every series with
 * the total in a badge on the bar under the pointer. Hover, or focus and
 * use the arrow keys, to read a point. Screen readers get a summary and a
 * hidden table. With `fill` the plot grows to the space its flex parent
 * gives it, at least 12rem, and `height` only applies before the first
 * layout.
 *
 * `legend="side"` puts the legend right of the plot (below it when the
 * chart is under 480px wide) as buttons that hide and show a series; the
 * hidden ones leave the drawing, the scale and the tooltip, not the table.
 *
 * `partialFrom` marks the first point whose bucket hasn't ended (today, or
 * this hour): lines draw dotted from the point before it, and its bar is
 * hatched, so a count still filling up doesn't read as a drop. A muted
 * series (the previous period) stays whole: its buckets have all ended.
 */
const props = withDefaults(
  defineProps<{
    points: ChartPoint[]
    series: ChartSeries[]
    height?: number
    fill?: boolean
    kind?: 'line' | 'bar' | 'stacked'
    partialFrom?: number
    legend?: 'top' | 'side'
  }>(),
  { height: 240, fill: false, kind: 'line', partialFrom: undefined, legend: 'top' },
)

// Static class strings, so Tailwind sees every one. Ten slots, a breakdown's
// top values: the four chart colors, then the same at two lighter steps.
// Past ten the colors repeat.
const PALETTE = [
  { line: 'stroke-chart-1', dot: 'fill-chart-1', swatch: 'bg-chart-1', key: 'border-chart-1' },
  { line: 'stroke-chart-2', dot: 'fill-chart-2', swatch: 'bg-chart-2', key: 'border-chart-2' },
  { line: 'stroke-chart-3', dot: 'fill-chart-3', swatch: 'bg-chart-3', key: 'border-chart-3' },
  { line: 'stroke-chart-4', dot: 'fill-chart-4', swatch: 'bg-chart-4', key: 'border-chart-4' },
  {
    line: 'stroke-chart-1/60',
    dot: 'fill-chart-1/60',
    swatch: 'bg-chart-1/60',
    key: 'border-chart-1/60',
  },
  {
    line: 'stroke-chart-2/60',
    dot: 'fill-chart-2/60',
    swatch: 'bg-chart-2/60',
    key: 'border-chart-2/60',
  },
  {
    line: 'stroke-chart-3/60',
    dot: 'fill-chart-3/60',
    swatch: 'bg-chart-3/60',
    key: 'border-chart-3/60',
  },
  {
    line: 'stroke-chart-4/60',
    dot: 'fill-chart-4/60',
    swatch: 'bg-chart-4/60',
    key: 'border-chart-4/60',
  },
  {
    line: 'stroke-chart-1/35',
    dot: 'fill-chart-1/35',
    swatch: 'bg-chart-1/35',
    key: 'border-chart-1/35',
  },
  {
    line: 'stroke-chart-2/35',
    dot: 'fill-chart-2/35',
    swatch: 'bg-chart-2/35',
    key: 'border-chart-2/35',
  },
] as const
type Tone = { line: string; dot: string; swatch: string; key: string }
const FIXED: Record<'muted' | 'other' | 'unset' | 'negative', Tone> = {
  negative: {
    line: 'stroke-error',
    dot: 'fill-error',
    swatch: 'bg-error',
    key: 'border-error',
  },
  muted: {
    line: 'stroke-base-content/40',
    dot: 'fill-base-content/40',
    swatch: 'bg-base-content/40',
    key: 'border-dashed border-base-content/40',
  },
  other: {
    line: 'stroke-base-content/45',
    dot: 'fill-base-content/45',
    swatch: 'bg-base-content/45',
    key: 'border-base-content/45',
  },
  unset: {
    line: 'stroke-base-content/20',
    dot: 'fill-base-content/20',
    swatch: 'bg-base-content/20',
    key: 'border-base-content/20',
  },
}

const tones = computed((): Tone[] => {
  let next = 0
  return props.series.map((s) =>
    s.tone === 'primary' ? (PALETTE[next++ % PALETTE.length] ?? PALETTE[0]) : FIXED[s.tone],
  )
})

function keyOf(s: ChartSeries): string {
  return s.key ?? s.name
}

// The legend's choice survives refetches and the clock's ticks, which hand
// over a new array of the same series; a different set of series starts over.
const hidden = ref(new Set<string>())
watch(
  () => props.series.map(keyOf).join('\n'),
  () => (hidden.value = new Set()),
)
/** The series drawn, with their index into `series` and `values`. */
const shown = computed(() =>
  props.series.map((s, i) => ({ s, i })).filter(({ s }) => !hidden.value.has(keyOf(s))),
)

function toggle(s: ChartSeries) {
  const key = keyOf(s)
  const next = new Set(hidden.value)
  if (next.has(key)) next.delete(key)
  else if (shown.value.length > 1) next.add(key)
  hidden.value = next
}

const barLike = computed(() => props.kind === 'bar' || props.kind === 'stacked')
const PAD = { right: 12, bottom: 28, left: 44 }
// Bars leave room above the tallest one for its badge.
const padTop = computed(() => (barLike.value ? 24 : 12))
// Muted is the previous period, dashed; dots mark the unfinished bucket.
const MUTED_DASH = '4 4'
const PARTIAL_DASH = '1 4'
const BADGE_WIDTH = 64
const hatchId = useId()
const stripeId = useId()
const TOOLTIP_WIDTH = 200
// The tooltip lists at most this many series, largest first, so a
// breakdown's twelve fit a third-width tile.
const TOOLTIP_ROWS = 8
const SIDE_LEGEND_MIN = 480

const box = ref<HTMLElement>()
const { width: boxWidth } = useElementSize(box)
const sideLegend = computed(
  () => props.legend === 'side' && (boxWidth.value || 600) >= SIDE_LEGEND_MIN,
)
// In fill mode the SVG sits absolutely in its box, so the box's height comes
// from the layout and never from the SVG it sizes. The box also gives the
// width, which a side legend narrows.
const plotBox = ref<HTMLElement>()
const { width: measured, height: measuredHeight } = useElementSize(plotBox)
// Before the first layout (and in tests) the box has no width yet.
const width = computed(() => measured.value || 600)
const drawHeight = computed(() => (props.fill && measuredHeight.value) || props.height)
const plotWidth = computed(() => Math.max(1, width.value - PAD.left - PAD.right))
const plotHeight = computed(() => Math.max(1, drawHeight.value - padTop.value - PAD.bottom))
const plotBottom = computed(() => padTop.value + plotHeight.value)
const band = computed(() => plotWidth.value / Math.max(1, props.points.length))

/**
 * A point's drawn values: each shown series, or when stacked the sums of
 * its values above zero and below it.
 */
function heights(p: ChartPoint): number[] {
  const values = shown.value.map(({ i }) => p.values[i] ?? 0)
  if (props.kind !== 'stacked') return values
  const sum = (keep: (v: number) => boolean) =>
    values.filter(keep).reduce((total, v) => total + v, 0)
  return [sum((v) => v > 0), sum((v) => v < 0)]
}

const ticks = computed(() => {
  const all = props.points.flatMap(heights)
  const max = Math.max(0, ...all)
  const min = Math.min(0, ...all)
  return max > 0 || min < 0 ? niceRange(min, max) : [0]
})
const lowest = computed(() => ticks.value[0] ?? 0)
const span = computed(() => (ticks.value[ticks.value.length - 1] ?? 0) - lowest.value || 1)

/** A point's x: spread edge to edge for lines, the band's middle for bars. */
function x(index: number): number {
  const count = props.points.length
  if (barLike.value) return PAD.left + band.value * (index + 0.5)
  if (count <= 1) return PAD.left + plotWidth.value / 2
  return PAD.left + (index / (count - 1)) * plotWidth.value
}

function y(value: number): number {
  return plotBottom.value - ((value - lowest.value) / span.value) * plotHeight.value
}

/** The zero line: the plot's bottom unless values go below zero. */
const baseline = computed(() => y(0))

/** The index the dotted part starts from, or the last index when nothing is unfinished. */
const split = computed(() => {
  const last = props.points.length - 1
  const from = props.partialFrom
  return from === undefined || from > last ? last : Math.max(0, from - 1)
})

// The area marks a lone line: under several it would hide the others.
const areaIndex = computed(() => {
  const primary = shown.value.filter(({ s }) => s.tone === 'primary')
  return primary.length === 1 ? primary[0]?.i : undefined
})

const lines = computed(() =>
  shown.value.map(({ s, i: seriesIndex }) => {
    const coords: Coord[] = props.points.map((p, i) => [x(i), y(p.values[seriesIndex] ?? 0)])
    const segments = monotoneSegments(coords)
    const last = coords.length - 1
    const whole = pathBetween(coords, segments, 0, last)
    const first = coords[0]
    const end = coords[last]
    const area =
      seriesIndex === areaIndex.value && first && end && last > 0
        ? `${whole} L${end[0]},${baseline.value} L${first[0]},${baseline.value} Z`
        : undefined
    // A muted series is an earlier period: its last bucket has ended.
    const solidTo = s.tone === 'muted' ? last : split.value
    return {
      ...s,
      key: keyOf(s),
      tone: s.tone,
      classes: tones.value[seriesIndex],
      solid: solidTo > 0 ? pathBetween(coords, segments, 0, solidTo) : '',
      partial: solidTo < last ? pathBetween(coords, segments, solidTo, last) : '',
      area,
      dot: last === 0 ? first : undefined,
    }
  }),
)

function display(value: number, s: ChartSeries | undefined): string {
  return `${formatNumber(value)}${s?.unit ?? ''}`
}

const bars = computed(() => {
  if (props.kind !== 'bar') return []
  const width = band.value * 0.7
  const showBadges = band.value >= 28 && props.points.length <= 31
  const unfinished = props.partialFrom ?? props.points.length
  return props.points.map((p, i) => {
    const value = p.values[0] ?? 0
    const top = y(value)
    return {
      key: p.t,
      d: barPath(x(i) - width / 2, top, width, baseline.value - top, 3),
      partial: i >= unfinished,
      badge: showBadges && value > 0 ? display(value, props.series[0]) : undefined,
      badgeX: x(i) - BADGE_WIDTH / 2,
      badgeY: top - 22,
    }
  })
})

/**
 * Each bar's segments in series order: values above zero stack up from the
 * zero line, values below it stack down. Only the top segment is rounded.
 */
const stacks = computed(() => {
  if (props.kind !== 'stacked') return []
  const width = band.value * 0.7
  const unfinished = props.partialFrom ?? props.points.length
  return props.points.map((p, i) => {
    let above = 0
    let below = 0
    const parts = shown.value.flatMap(({ i: seriesIndex }) => {
      const value = p.values[seriesIndex] ?? 0
      if (value > 0) {
        const from = above
        above += value
        return [{ seriesIndex, top: y(above), bottom: y(from), up: true }]
      }
      if (value < 0) {
        const from = below
        below += value
        return [{ seriesIndex, top: y(from), bottom: y(below), up: false }]
      }
      return []
    })
    const roundAt = parts.findLastIndex((part) => part.up)
    const total = above
    const top = y(total)
    const bottom = y(below)
    return {
      key: p.t,
      segments: parts.map((part, n) => ({
        key: keyOf(props.series[part.seriesIndex] ?? { name: '', tone: 'primary' }),
        d: barPath(
          x(i) - width / 2,
          part.top,
          width,
          part.bottom - part.top,
          n === roundAt ? 3 : 0,
        ),
        class: tones.value[part.seriesIndex]?.dot,
      })),
      // A bar with nothing above zero has square segments, so its outline
      // must not round the corners at the zero line.
      outline: barPath(x(i) - width / 2, top, width, bottom - top, total > 0 ? 3 : 0),
      partial: i >= unfinished,
      badge: total > 0 ? display(total, shown.value[0]?.s) : undefined,
      badgeX: x(i) - BADGE_WIDTH / 2,
      badgeY: top - 22,
    }
  })
})
const activeStack = computed(() =>
  active.value === undefined ? undefined : stacks.value[active.value],
)

// A date label needs about 90px, so narrow plots (a phone, a third-width
// tile) get fewer than five.
const X_LABEL_ROOM = 90
const xLabels = computed(() => {
  const fit = Math.max(2, Math.min(5, Math.floor(plotWidth.value / X_LABEL_ROOM)))
  const indexes = spreadIndexes(props.points.length, fit)
  return indexes.map((i, n) => ({
    i,
    label: props.points[i]?.label ?? '',
    anchor:
      indexes.length === 1
        ? 'middle'
        : n === 0
          ? 'start'
          : n === indexes.length - 1
            ? 'end'
            : 'middle',
  }))
})

const active = ref<number>()
const activePoint = computed(() =>
  active.value === undefined ? undefined : props.points[active.value],
)
const activeText = computed(() => {
  const point = activePoint.value
  if (!point) return ''
  const values = shown.value.map(({ s, i }) => `${s.name} ${display(point.values[i] ?? 0, s)}`)
  return `${point.label}: ${values.join(', ')}`
})

/** The tooltip's rows: every shown series, or the largest when too many. */
const tooltipRows = computed(() => {
  const point = activePoint.value
  if (!point) return { rows: [], more: 0, total: undefined }
  const all = shown.value.map(({ s, i }) => ({
    key: keyOf(s),
    name: s.name,
    swatch: tones.value[i]?.swatch,
    value: point.values[i] ?? 0,
    s,
  }))
  const rows =
    all.length > TOOLTIP_ROWS
      ? [...all].sort((a, b) => b.value - a.value).slice(0, TOOLTIP_ROWS)
      : all
  const total =
    props.kind === 'stacked'
      ? display(
          all.reduce((sum, row) => sum + Math.max(0, row.value), 0),
          all[0]?.s,
        )
      : undefined
  return { rows, more: all.length - rows.length, total }
})
const tooltipHeight = computed(() => {
  const { rows, more, total } = tooltipRows.value
  return 32 + 18 * (rows.length + (more ? 1 : 0) + (total ? 1 : 0))
})
const tooltipX = computed(() => {
  if (active.value === undefined) return 0
  const px = x(active.value)
  return px + 12 + TOOLTIP_WIDTH > width.value ? px - 12 - TOOLTIP_WIDTH : px + 12
})
const tooltipOnLeft = computed(() => active.value !== undefined && tooltipX.value < x(active.value))

function onPointer(event: PointerEvent) {
  const count = props.points.length
  if (!count) return
  const bounds = (event.currentTarget as SVGElement).getBoundingClientRect()
  const offset = event.clientX - bounds.left - PAD.left
  const index = barLike.value
    ? Math.floor(offset / band.value)
    : count === 1
      ? 0
      : Math.round((offset / plotWidth.value) * (count - 1))
  active.value = Math.min(count - 1, Math.max(0, index))
}

function onKey(event: KeyboardEvent) {
  const last = props.points.length - 1
  if (last < 0) return
  const current = active.value ?? last
  const next: Record<string, number> = {
    ArrowLeft: Math.max(0, current - 1),
    ArrowRight: Math.min(last, current + 1),
    Home: 0,
    End: last,
  }
  if (event.key in next) {
    event.preventDefault()
    active.value = next[event.key]
  } else if (event.key === 'Escape') {
    active.value = undefined
  }
}

const summary = computed(() => {
  const names = props.series.map((s) => s.name).join(' and ')
  const first = props.points[0]
  const last = props.points[props.points.length - 1]
  if (!first || !last) return `${names}: no data for this range`
  const totals = props.series.map(
    (s, i) =>
      `${s.name} total ${formatNumber(props.points.reduce((sum, p) => sum + (p.values[i] ?? 0), 0))}`,
  )
  return `${names} from ${first.label} to ${last.label}. ${totals.join(', ')}.`
})
</script>

<template>
  <div ref="box" class="relative w-full" :class="{ 'flex flex-1 flex-col': fill }">
    <ul
      v-if="legend === 'top' && series.length > 1"
      class="mb-2 flex flex-wrap gap-4 text-xs text-base-content/70"
      aria-hidden="true"
    >
      <li v-for="(s, i) in series" :key="keyOf(s)" class="flex items-center gap-1.5">
        <span class="w-4 border-t-2" :class="tones[i]?.key"></span>
        {{ s.name }}
      </li>
    </ul>
    <div
      :class="{
        'flex gap-4': sideLegend,
        'flex flex-1 flex-col': fill && !sideLegend,
        'flex-1': fill,
      }"
    >
      <div
        ref="plotBox"
        :class="{ 'relative min-h-48 flex-1': fill, 'min-w-0 flex-1': sideLegend }"
      >
        <svg
          :width="width"
          :height="drawHeight"
          :viewBox="`0 0 ${width} ${drawHeight}`"
          role="img"
          :aria-label="summary"
          :tabindex="points.length ? 0 : undefined"
          class="block overflow-visible rounded-field focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-primary"
          :class="{ 'absolute inset-0': fill }"
          @pointermove="onPointer"
          @pointerleave="active = undefined"
          @focus="active = points.length ? points.length - 1 : undefined"
          @blur="active = undefined"
          @keydown="onKey"
        >
          <g aria-hidden="true">
            <g v-for="tick in ticks" :key="tick">
              <line
                :x1="PAD.left"
                :x2="width - PAD.right"
                :y1="y(tick)"
                :y2="y(tick)"
                class="stroke-base-300"
                :stroke-dasharray="tick === 0 ? undefined : '2 4'"
              />
              <text
                :x="PAD.left - 8"
                :y="y(tick)"
                text-anchor="end"
                dominant-baseline="middle"
                class="fill-base-content/70 text-xs tabular-nums"
              >
                {{ formatCompactNumber(tick) }}
              </text>
            </g>
            <text
              v-for="tick in xLabels"
              :key="tick.i"
              :x="x(tick.i)"
              :y="drawHeight - 8"
              :text-anchor="tick.anchor"
              class="fill-base-content/70 text-xs"
            >
              {{ tick.label }}
            </text>

            <template v-if="points.length && kind === 'stacked'">
              <defs>
                <pattern
                  :id="stripeId"
                  width="6"
                  height="6"
                  patternUnits="userSpaceOnUse"
                  patternTransform="rotate(45)"
                >
                  <line x1="0" y1="0" x2="0" y2="6" stroke-width="2" class="stroke-base-100" />
                </pattern>
              </defs>
              <g v-for="bar in stacks" :key="bar.key" data-part="stack">
                <path
                  v-for="segment in bar.segments"
                  :key="segment.key"
                  :d="segment.d"
                  :class="segment.class"
                  data-part="segment"
                />
                <path
                  v-if="bar.partial && bar.outline"
                  :d="bar.outline"
                  :fill="`url(#${stripeId})`"
                />
              </g>
              <foreignObject
                v-if="activeStack?.badge"
                :x="activeStack.badgeX"
                :y="activeStack.badgeY"
                :width="BADGE_WIDTH"
                height="20"
                class="pointer-events-none overflow-visible"
              >
                <div class="flex justify-center">
                  <span
                    class="rounded-field border border-base-300 bg-base-100 px-1 text-xs leading-4 font-medium tabular-nums"
                    data-part="badge"
                    >{{ activeStack.badge }}</span
                  >
                </div>
              </foreignObject>
            </template>
            <template v-else-if="points.length && kind === 'bar'">
              <defs>
                <pattern
                  :id="hatchId"
                  width="6"
                  height="6"
                  patternUnits="userSpaceOnUse"
                  patternTransform="rotate(45)"
                >
                  <rect width="6" height="6" class="fill-chart-1/20" />
                  <line x1="0" y1="0" x2="0" y2="6" stroke-width="2" class="stroke-chart-1" />
                </pattern>
              </defs>
              <path
                v-for="bar in bars"
                :key="bar.key"
                :d="bar.d"
                :fill="bar.partial ? `url(#${hatchId})` : undefined"
                :class="bar.partial ? undefined : tones[0]?.dot"
              />
              <template v-for="bar in bars" :key="`badge-${bar.key}`">
                <foreignObject
                  v-if="bar.badge"
                  :x="bar.badgeX"
                  :y="bar.badgeY"
                  :width="BADGE_WIDTH"
                  height="20"
                  class="pointer-events-none overflow-visible"
                >
                  <div class="flex justify-center">
                    <span
                      class="rounded-field border bg-base-100 px-1 text-xs leading-4 font-medium tabular-nums"
                      :class="tones[0]?.key"
                      >{{ bar.badge }}</span
                    >
                  </div>
                </foreignObject>
              </template>
            </template>
            <template v-else-if="points.length">
              <template v-for="s in lines" :key="`area-${s.key}`">
                <path v-if="s.area" :d="s.area" class="fill-chart-1/10" />
              </template>
              <template v-for="s in lines" :key="`line-${s.key}`">
                <path
                  v-if="s.solid"
                  :d="s.solid"
                  fill="none"
                  stroke-linejoin="round"
                  stroke-linecap="round"
                  :stroke-dasharray="s.tone === 'muted' ? MUTED_DASH : undefined"
                  class="stroke-2"
                  :class="s.classes?.line"
                  data-part="solid"
                />
                <path
                  v-if="s.partial"
                  :d="s.partial"
                  fill="none"
                  stroke-linecap="round"
                  :stroke-dasharray="PARTIAL_DASH"
                  class="stroke-2"
                  :class="s.classes?.line"
                  data-part="partial"
                />
                <circle v-if="s.dot" :cx="s.dot[0]" :cy="s.dot[1]" r="3" :class="s.classes?.dot" />
              </template>
            </template>

            <g v-if="active !== undefined && activePoint">
              <line
                :x1="x(active)"
                :x2="x(active)"
                :y1="padTop"
                :y2="plotBottom"
                class="stroke-base-content/30"
              />
              <circle
                v-for="entry in barLike ? [] : shown"
                :key="keyOf(entry.s)"
                :cx="x(active)"
                :cy="y(activePoint.values[entry.i] ?? 0)"
                r="4"
                class="stroke-base-100 stroke-2"
                :class="tones[entry.i]?.dot"
              />
              <!-- HTML inside the SVG, so the tooltip is placed with attributes rather than an inline style. -->
              <foreignObject
                :x="tooltipX"
                :y="padTop"
                :width="TOOLTIP_WIDTH"
                :height="tooltipHeight"
                class="pointer-events-none overflow-visible"
              >
                <div class="flex" :class="tooltipOnLeft ? 'justify-end' : 'justify-start'">
                  <div
                    class="flex flex-col gap-0.5 rounded-box border border-base-300 bg-raised px-2.5 py-1.5 text-xs shadow-md"
                  >
                    <span class="font-medium whitespace-nowrap">{{ activePoint.label }}</span>
                    <span
                      v-for="row in tooltipRows.rows"
                      :key="row.key"
                      class="flex items-center gap-2 whitespace-nowrap"
                    >
                      <span class="size-2 shrink-0 rounded-full" :class="row.swatch"></span>
                      <span class="truncate text-base-content/70">{{ row.name }}</span>
                      <span class="ml-auto font-medium tabular-nums">{{
                        display(row.value, row.s)
                      }}</span>
                    </span>
                    <span v-if="tooltipRows.more" class="text-base-content/70">
                      {{ tooltipRows.more }} more
                    </span>
                    <span
                      v-if="tooltipRows.total"
                      class="flex items-center gap-2 border-t border-base-300 pt-0.5 whitespace-nowrap"
                    >
                      <span class="text-base-content/70">Total</span>
                      <span class="ml-auto font-medium tabular-nums">{{ tooltipRows.total }}</span>
                    </span>
                  </div>
                </div>
              </foreignObject>
            </g>
          </g>
        </svg>
      </div>
      <ul
        v-if="legend === 'side' && series.length > 1"
        class="flex text-xs"
        :class="sideLegend ? 'w-40 shrink-0 flex-col gap-0.5' : 'mt-2 flex-wrap gap-x-2 gap-y-0.5'"
        aria-label="Series"
      >
        <li v-for="(s, i) in series" :key="keyOf(s)" class="min-w-0">
          <button
            type="button"
            class="flex w-full min-w-0 items-center gap-1.5 rounded-field px-1 py-0.5 text-left hover:bg-base-200 focus-visible:outline-2 focus-visible:outline-primary"
            :class="hidden.has(keyOf(s)) ? 'text-base-content/50' : 'text-base-content/80'"
            :aria-pressed="!hidden.has(keyOf(s))"
            @click="toggle(s)"
          >
            <span
              class="size-2.5 shrink-0 rounded-full"
              :class="hidden.has(keyOf(s)) ? 'border border-base-content/40' : tones[i]?.swatch"
            ></span>
            <span class="truncate">{{ s.name }}</span>
          </button>
        </li>
      </ul>
    </div>
    <p
      v-if="!points.length"
      class="absolute inset-0 flex items-center justify-center text-sm text-base-content/70"
    >
      No data for this range
    </p>
    <p class="sr-only" aria-live="polite">{{ activeText }}</p>
    <!-- Tables ignore sr-only's 1px box: the wrapper clips it, or the table
         keeps its full height and stretches the page. -->
    <div class="sr-only">
      <table>
        <caption>
          {{
            series.map((s) => s.name).join(' and ')
          }}
          over time
        </caption>
        <thead>
          <tr>
            <th scope="col">Time</th>
            <th v-for="s in series" :key="keyOf(s)" scope="col">{{ s.name }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="point in points" :key="point.t">
            <th scope="row">{{ point.label }}</th>
            <td v-for="(s, i) in series" :key="keyOf(s)">{{ display(point.values[i] ?? 0, s) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </div>
</template>
