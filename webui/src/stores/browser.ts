/**
 * Directory browsing state: current directory, listing, view mode, sort,
 * filters, selection, and back/forward history.
 *
 * A single `loadSeq` counter discards responses from superseded requests so
 * fast navigation cannot paint a stale directory.
 */

import { computed, ref } from 'vue'
import * as api from '@/api/client'
import type { AssetKind, AssetStatus, Entry, SortKey, SortOrder } from '@/api/types'
import { normalizeRelPath, dirname } from '@/utils/path'
import { reportError } from './toast'

export type ViewMode = 'list' | 'grid'

const VIEW_KEY = 'linker.viewMode'

function readViewMode(): ViewMode {
  try {
    const stored = localStorage.getItem(VIEW_KEY)
    if (stored === 'list' || stored === 'grid') return stored
  } catch {
    /* ignore */
  }
  return 'grid'
}

const currentDir = ref<string>('')
const entries = ref<Entry[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const viewMode = ref<ViewMode>(readViewMode())
const sortKey = ref<SortKey>('name')
const sortOrder = ref<SortOrder>('asc')
const filterTag = ref<string | null>(null)
const filterStatus = ref<AssetStatus | null>(null)
const selectedPaths = ref<string[]>([])
const focusIndex = ref<number>(0)
const dropActive = ref(false)

const history = ref<string[]>([''])
const historyIndex = ref(0)

let loadSeq = 0
let abortController: AbortController | null = null

const canGoBack = computed(() => historyIndex.value > 0)
const canGoForward = computed(() => historyIndex.value < history.value.length - 1)

const selectedEntries = computed<Entry[]>(() => {
  const set = new Set(selectedPaths.value)
  return entries.value.filter((entry) => set.has(entry.relPath))
})

const focusedEntry = computed<Entry | null>(() => entries.value[focusIndex.value] ?? null)

const hasFilters = computed(() => filterTag.value !== null || filterStatus.value !== null)

/**
 * Tags to *emphasise* rather than filter by.
 *
 * Filtering (above) hides non-matching rows and costs a server round-trip.
 * Highlighting keeps every row visible and only marks the matching ones, so a
 * user can see "which of these carry tag X" without losing the rest of the
 * folder. The two are deliberately separate channels.
 */
const highlightTags = ref<string[]>([])

function readHighlightTags(): string[] {
  try {
    const raw = localStorage.getItem('linker.highlightTags')
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    return Array.isArray(parsed) ? parsed.filter((v): v is string => typeof v === 'string') : []
  } catch {
    return []
  }
}

highlightTags.value = readHighlightTags()

const hasHighlights = computed(() => highlightTags.value.length > 0)

/** True when the entry carries at least one highlighted tag. */
function isHighlighted(entry: Entry): boolean {
  if (highlightTags.value.length === 0) return false
  return entry.tags.some((tag) => highlightTags.value.includes(tag))
}

export function toggleHighlightTag(tag: string): void {
  const list = highlightTags.value
  highlightTags.value = list.includes(tag) ? list.filter((t) => t !== tag) : [...list, tag]
  try {
    localStorage.setItem('linker.highlightTags', JSON.stringify(highlightTags.value))
  } catch {
    /* ignore */
  }
}

export function clearHighlightTags(): void {
  highlightTags.value = []
  try {
    localStorage.removeItem('linker.highlightTags')
  } catch {
    /* ignore */
  }
}

/** Visible entries with directories first, then by the active sort. */
const sortedEntries = computed<Entry[]>(() => {
  const list = [...entries.value]
  const dir = sortOrder.value === 'asc' ? 1 : -1
  list.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1
    let result: number
    switch (sortKey.value) {
      case 'mtime':
        result = a.mtimeMs - b.mtimeMs
        break
      case 'size':
        result = a.size - b.size
        break
      default:
        result = a.name.localeCompare(b.name, 'zh-Hans-CN', { numeric: true })
    }
    return result * dir
  })
  return list
})

export function setViewMode(mode: ViewMode): void {
  viewMode.value = mode
  try {
    localStorage.setItem(VIEW_KEY, mode)
  } catch {
    /* ignore */
  }
}

export function toggleViewMode(): void {
  setViewMode(viewMode.value === 'grid' ? 'list' : 'grid')
}

export function setSort(key: SortKey): void {
  if (sortKey.value === key) {
    sortOrder.value = sortOrder.value === 'asc' ? 'desc' : 'asc'
  } else {
    sortKey.value = key
    sortOrder.value = 'asc'
  }
  void refresh()
}

export function setFilterTag(tag: string | null): void {
  filterTag.value = tag
  void refresh()
}

export function setFilterStatus(status: AssetStatus | null): void {
  filterStatus.value = status
  void refresh()
}

export function clearFilters(): void {
  filterTag.value = null
  filterStatus.value = null
  void refresh()
}

export function setSelection(paths: string[]): void {
  selectedPaths.value = paths
}

export function selectOne(path: string): void {
  selectedPaths.value = [path]
}

export function clearSelection(): void {
  selectedPaths.value = []
}

export function setFocusIndex(index: number): void {
  const max = sortedEntries.value.length - 1
  focusIndex.value = Math.max(0, Math.min(index, Math.max(max, 0)))
}

export function moveFocus(delta: number, extendSelection = false): void {
  const next = Math.max(0, Math.min(focusIndex.value + delta, sortedEntries.value.length - 1))
  focusIndex.value = next
  const entry = sortedEntries.value[next]
  if (entry && extendSelection) {
    const existing = new Set(selectedPaths.value)
    existing.add(entry.relPath)
    selectedPaths.value = [...existing]
  } else if (entry) {
    selectedPaths.value = [entry.relPath]
  }
}

/** Loads a directory listing. `pushHistory=false` is used by refresh. */
export async function loadDirectory(path: string, pushHistory = true): Promise<void> {
  const target = normalizeRelPath(path)
  const seq = ++loadSeq
  abortController?.abort()
  const controller = new AbortController()
  abortController = controller

  loading.value = true
  error.value = null

  try {
    const response = await api.listDirectory(
      {
        path: target,
        sort: sortKey.value,
        order: sortOrder.value,
        tag: filterTag.value,
        status: filterStatus.value,
      },
      controller.signal,
    )
    if (seq !== loadSeq) return
    entries.value = response.entries ?? []
    currentDir.value = response.path ?? target
    focusIndex.value = 0
    if (pushHistory) pushHistoryEntry(currentDir.value)
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') return
    if (seq !== loadSeq) return
    entries.value = []
    error.value = cause instanceof Error ? cause.message : String(cause)
    reportError(cause)
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

function pushHistoryEntry(path: string): void {
  const trimmed = history.value.slice(0, historyIndex.value + 1)
  if (trimmed[trimmed.length - 1] === path) {
    history.value = trimmed
    historyIndex.value = trimmed.length - 1
    return
  }
  history.value = [...trimmed, path]
  historyIndex.value = history.value.length - 1
}

export async function refresh(): Promise<void> {
  await loadDirectory(currentDir.value, false)
}

export async function goBack(): Promise<void> {
  if (!canGoBack.value) return
  historyIndex.value -= 1
  const target = history.value[historyIndex.value] ?? ''
  await loadDirectory(target, false)
}

export async function goForward(): Promise<void> {
  if (!canGoForward.value) return
  historyIndex.value += 1
  const target = history.value[historyIndex.value] ?? ''
  await loadDirectory(target, false)
}

export async function goUp(): Promise<void> {
  const parent = dirname(currentDir.value)
  if (parent === currentDir.value) return
  await enterDirectory(parent)
}

export async function enterDirectory(path: string): Promise<void> {
  selectedPaths.value = []
  focusIndex.value = 0
  await loadDirectory(path)
}

/** Finds an entry by path in the current listing. */
export function entryByPath(path: string): Entry | null {
  return entries.value.find((entry) => entry.relPath === path) ?? null
}

/** Re-reads one entry's mutable fields after a version/tag change. */
export function patchEntry(relPath: string, patch: Partial<Entry>): void {
  entries.value = entries.value.map((entry) =>
    entry.relPath === relPath ? { ...entry, ...patch } : entry,
  )
}

export function setDropActive(active: boolean): void {
  dropActive.value = active
}

/** Kind of a directory entry, used to pick a preview surface. */
export function entryKind(entry: Entry): AssetKind {
  return entry.kind
}

export function useBrowser() {
  return {
    currentDir,
    entries,
    sortedEntries,
    highlightTags,
    hasHighlights,
    isHighlighted,
    toggleHighlightTag,
    clearHighlightTags,
    loading,
    error,
    viewMode,
    sortKey,
    sortOrder,
    filterTag,
    filterStatus,
    selectedPaths,
    selectedEntries,
    focusIndex,
    focusedEntry,
    hasFilters,
    canGoBack,
    canGoForward,
    dropActive,
    refresh,
    loadDirectory,
    enterDirectory,
    goBack,
    goForward,
    goUp,
    setViewMode,
    toggleViewMode,
    setSort,
    setFilterTag,
    setFilterStatus,
    clearFilters,
    selectOne,
    setSelection,
    clearSelection,
    setFocusIndex,
    moveFocus,
    patchEntry,
    setDropActive,
    entryByPath,
    entryKind,
  }
}
