/**
 * Shared navigation actions.
 *
 * Kept outside the components so the tree, the browser and the search palette
 * all open a file the same way: reset the detail panel to the working file,
 * then open (or re-focus) its tab.
 */

import type { AssetKind, Entry } from '@/api/types'
import { loadAsset, resetDetail, selectVersion } from '@/stores/asset'
import { enterDirectory, refresh, setSelection } from '@/stores/browser'
import { activateTab, openTab } from '@/stores/tabs'
import { toastInfo } from '@/stores/toast'
import { openDialog, type PickedTarget, type RelationDraft } from './dialogState'
import zhCN from '@/locales/zh-CN'

/** Opens the working file of an entry in a tab. False when it is not an asset. */
export function openEntryAsTab(entry: Entry): boolean {
  if (entry.isDir || !entry.assetId) return false
  openTab({
    assetId: entry.assetId,
    relPath: entry.relPath,
    name: entry.name,
    kind: entry.kind,
  })
  return true
}

/** Loads an asset detail into the right panel, showing the working file. */
export function focusAsset(assetId: string): void {
  selectVersion(null)
  void loadAsset(assetId)
}

/** Opens a tab pinned to a historical version. View-only; never writes disk. */
export function openVersionTab(input: {
  assetId: string
  relPath: string
  name: string
  kind: AssetKind
  versionId: string
  versionName: string
}): void {
  const tab = openTab({
    assetId: input.assetId,
    relPath: input.relPath,
    name: input.name,
    kind: input.kind,
    versionId: input.versionId,
    versionName: input.versionName,
  })
  activateTab(tab.id)
}

/** Directory click / file open, shared by the tree, rows and the palette. */
export function activateEntry(entry: Entry): void {
  if (entry.isDir) {
    void enterDirectory(entry.relPath)
    resetDetail()
    return
  }
  if (!openEntryAsTab(entry)) {
    toastInfo(zhCN.status.unversionedHint)
    return
  }
  focusAsset(entry.assetId as string)
  setSelection([entry.relPath])
}

/** Opens the target picker and hands the choice to a callback. */
export function pickTarget(
  onPick: (target: PickedTarget) => void,
  options: { allowVersion?: boolean; returnDraft?: RelationDraft | null } = {},
): void {
  openDialog('target-picker', {
    allowVersion: options.allowVersion ?? true,
    onPick,
    returnDraft: options.returnDraft ?? null,
  })
}

/** Re-reads the current directory after any mutation. */
export function refreshDirectory(): void {
  void refresh()
}
