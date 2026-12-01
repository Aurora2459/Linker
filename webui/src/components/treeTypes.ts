/** Shared tree node cache shape (one entry per expanded directory). */

import type { Entry } from '@/api/types'

export interface NodeState {
  loaded: boolean
  loading: boolean
  expanded: boolean
  children: Entry[]
  error: string | null
}

export function emptyNode(): NodeState {
  return { loaded: false, loading: false, expanded: false, children: [], error: null }
}
