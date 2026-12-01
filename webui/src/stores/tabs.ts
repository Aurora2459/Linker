/**
 * Open-tab state. The first tab is a permanent directory-browser tab so
 * switching between files never loses the browsing context or its scroll
 * position; file tabs are closable and remember their own scroll offset.
 */

import { computed, ref } from 'vue'
import zhCN from '@/locales/zh-CN'
import type { AssetKind } from '@/api/types'
import { basename } from '@/utils/path'

export interface FileTab {
  /** Stable tab id, distinct from the asset id (same asset may appear twice). */
  id: string
  assetId: string
  relPath: string
  name: string
  kind: AssetKind
  /** null = working file; otherwise the version being displayed. */
  shownVersionId: string | null
  shownVersionName: string | null
  /** Preserved scroll offset for switching back. */
  scrollTop: number
  /** Editor dirty flag, reported by the markdown/text editor. */
  dirty: boolean
  /** Read-only viewing surface (historical version). */
  readOnly: boolean
}

const BROWSER_TAB = 'browser'

const tabs = ref<FileTab[]>([])
const activeId = ref<string>(BROWSER_TAB)

let seq = 0

const activeTab = computed<FileTab | null>(() => tabs.value.find((tab) => tab.id === activeId.value) ?? null)
const isBrowserActive = computed(() => activeId.value === BROWSER_TAB)
const dirtyTabs = computed<FileTab[]>(() => tabs.value.filter((tab) => tab.dirty))

export function activateBrowser(): void {
  activeId.value = BROWSER_TAB
}

export function activateTab(id: string): void {
  if (id !== BROWSER_TAB && !tabs.value.some((tab) => tab.id === id)) return
  activeId.value = id
}

export interface OpenTabInput {
  assetId: string
  relPath: string
  name?: string
  kind: AssetKind
  versionId?: string | null
  versionName?: string | null
}

/**
 * Opens (or re-focuses) a file tab. A tab is keyed by asset + version so the
 * working file and a specific historical version can be open side by side.
 */
export function openTab(input: OpenTabInput): FileTab {
  const versionId = input.versionId ?? null
  const existing = tabs.value.find(
    (tab) => tab.assetId === input.assetId && tab.shownVersionId === versionId,
  )
  if (existing) {
    existing.relPath = input.relPath
    existing.name = input.name ?? basename(input.relPath)
    existing.readOnly = versionId !== null
    activeId.value = existing.id
    return existing
  }

  seq += 1
  const tab: FileTab = {
    id: `tab-${seq}`,
    assetId: input.assetId,
    relPath: input.relPath,
    name: input.name ?? basename(input.relPath),
    kind: input.kind,
    shownVersionId: versionId,
    shownVersionName: input.versionName ?? null,
    scrollTop: 0,
    dirty: false,
    readOnly: versionId !== null,
  }
  tabs.value = [...tabs.value, tab]
  activeId.value = tab.id
  return tab
}

export function closeTab(id: string): void {
  const index = tabs.value.findIndex((tab) => tab.id === id)
  if (index === -1) return
  const closing = tabs.value[index]
  if (!closing) return
  const remaining = tabs.value.filter((tab) => tab.id !== id)
  tabs.value = remaining
  if (activeId.value === id) {
    const neighbour = remaining[Math.min(index, remaining.length - 1)]
    activeId.value = neighbour ? neighbour.id : BROWSER_TAB
  }
}

export function closeOtherTabs(id: string): void {
  tabs.value = tabs.value.filter((tab) => tab.id === id)
  activeId.value = tabs.value.some((tab) => tab.id === id) ? id : BROWSER_TAB
}

export function closeAllTabs(): void {
  tabs.value = []
  activeId.value = BROWSER_TAB
}

/** Closes tabs without unsaved editor changes. */
export function closeCleanTabs(): void {
  const remaining = tabs.value.filter((tab) => tab.dirty)
  tabs.value = remaining
  if (!remaining.some((tab) => tab.id === activeId.value)) activeId.value = BROWSER_TAB
}

export function setTabDirty(id: string, dirty: boolean): void {
  const tab = tabs.value.find((item) => item.id === id)
  if (tab) tab.dirty = dirty
}

export function setTabScroll(id: string, scrollTop: number): void {
  const tab = tabs.value.find((item) => item.id === id)
  if (tab) tab.scrollTop = scrollTop
}

export function setTabVersion(id: string, versionId: string | null, versionName: string | null): void {
  const tab = tabs.value.find((item) => item.id === id)
  if (!tab) return
  tab.shownVersionId = versionId
  tab.shownVersionName = versionName
  tab.readOnly = versionId !== null
}

/** Updates the tab's path after a rename/move and re-sorts labels. */
export function renameTabAsset(assetId: string, relPath: string): void {
  const name = basename(relPath)
  for (const tab of tabs.value) {
    if (tab.assetId === assetId) {
      tab.relPath = relPath
      tab.name = name
    }
  }
}

/** Closes any tab showing the given asset (used after delete). */
export function closeAssetTabs(assetId: string): void {
  const doomed = tabs.value.filter((tab) => tab.assetId === assetId).map((tab) => tab.id)
  for (const id of doomed) closeTab(id)
}

export function tabTitle(tab: FileTab): string {
  if (tab.shownVersionName) return `${tab.name} · ${tab.shownVersionName}`
  return tab.name || zhCN.tabs.untitled
}

export function useTabs() {
  return {
    BROWSER_TAB,
    tabs,
    activeId,
    activeTab,
    isBrowserActive,
    dirtyTabs,
    activateBrowser,
    activateTab,
    openTab,
    closeTab,
    closeOtherTabs,
    closeAllTabs,
    closeCleanTabs,
    setTabDirty,
    setTabScroll,
    setTabVersion,
    renameTabAsset,
    closeAssetTabs,
    tabTitle,
  }
}
