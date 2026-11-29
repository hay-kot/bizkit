import type { Funnel, GoalKind, Step } from '@/queries/analytics'

/** A funnel being edited: name, window and 2 to 8 ordered steps. */
export interface FunnelDraft {
  name: string
  windowDays: number
  steps: { kind: GoalKind; match: string }[]
}

export const MIN_STEPS = 2
export const MAX_STEPS = 8

/** A funnel's window and steps, without a name: what a funnel insight holds. */
export type FunnelSteps = Omit<FunnelDraft, 'name'>

const EVENT_NAME = /^[A-Za-z0-9_.:-]{1,64}$/
/** The server's cap on a stored page path. */
const MAX_PATH = 512

/** True when `name` passes the server's event name rule. */
export function isEventName(name: string): boolean {
  return EVENT_NAME.test(name)
}

/**
 * What is wrong with a step, as the server would say it, or undefined. A
 * page step is a path starting with / (a trailing * makes it a prefix).
 */
export function stepProblem(step: { kind: GoalKind; match: string }): string | undefined {
  const match = step.match.trim()
  if (step.kind === 'event') return isEventName(match) ? undefined : 'needs an event name'
  const path = match.endsWith('*') ? match.slice(0, -1) : match
  if (!path.startsWith('/') || /[*?#\s]/.test(path)) return 'needs a path starting with /'
  return storedPath(path).length <= MAX_PATH ? undefined : 'has a path that is too long'
}

/** A path percent-encoded as the server stores it, so the cap counts the same bytes. */
function storedPath(path: string): string {
  try {
    return new URL(path, 'http://h').pathname
  } catch {
    return path
  }
}

/** True when a window is a whole number of days the server takes. */
export function isWindow(days: unknown): days is number {
  return typeof days === 'number' && Number.isInteger(days) && days >= 1 && days <= 90
}

/** A blank draft with two steps to fill in. */
export function emptyFunnel(): FunnelDraft {
  return {
    name: '',
    windowDays: 7,
    steps: [
      { kind: 'page', match: '/' },
      { kind: 'event', match: '' },
    ],
  }
}

/** A saved funnel as a draft, for its edit panel. */
export function draftOf(funnel: Funnel): FunnelDraft {
  return {
    name: funnel.name,
    windowDays: funnel.window_days,
    steps: funnel.steps.map((step) => ({ ...step })),
  }
}

/** The API body fields of a draft, with matches trimmed. */
export function funnelBody(draft: FunnelDraft): {
  name: string
  window_days: number
  steps: Step[]
} {
  return {
    name: draft.name.trim(),
    window_days: draft.windowDays,
    steps: draft.steps.map((step) => ({ kind: step.kind, match: step.match.trim() })),
  }
}

/** A step as a short phrase, such as "Visit /pricing". */
export function describeStep(step: Step): string {
  return step.kind === 'page' ? `Visit ${step.match}` : step.match
}
