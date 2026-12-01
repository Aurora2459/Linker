/**
 * Typed payloads for the single-modal registry in `stores/ui`.
 *
 * The store only tracks *which* dialog is open, so the arguments each dialog
 * needs live here. One ref holds the payload of the open dialog and a sequence
 * counter forces a fresh mount when the same kind is re-opened for another
 * target (rename file A, then rename file B).
 */

import { ref } from 'vue'
import type {
  AssetKind,
  Entry,
  IntegrityReport,
  RebindCandidate,
  Tag,
  VersionInfo,
} from '@/api/types'
import { closeModal, openModal, type ModalKind } from '@/stores/ui'

/** A target chosen in the picker: a file, optionally pinned to one version. */
export interface PickedTarget {
  assetId: string
  relPath: string
  name: string
  kind: AssetKind
  versionId: string | null
  versionName: string | null
}

export interface RelationDraft {
  mode: 'create' | 'edit'
  /** Endpoint the relation is attached to (current asset or shown version). */
  assetId: string
  versionId: string | null
  direction: 'out' | 'in'
  target: PickedTarget | null
  label: string
  description: string
  /** Set in edit mode. */
  relationId: string | null
}

export type EditConflictAction = 'reload' | 'overwrite' | 'save-as'

export interface EditConflictPayload {
  assetId: string
  name: string
  relPath: string
  /** Content the user has in the editor right now. */
  myContent: string
  /** Content the server read from disk. */
  theirContent: string
  /** Hash the server reported, used for an explicit overwrite. */
  theirHash: string
  resolve: (action: EditConflictAction, copyPath?: string) => Promise<void>
}

export interface TargetPickerPayload {
  /** Version pinning is only offered where the contract allows it. */
  allowVersion: boolean
  onPick: (target: PickedTarget) => void
  /**
   * Draft to restore when the picker closes. The picker replaces the current
   * dialog, so the relation draft must survive the round trip.
   */
  returnDraft?: RelationDraft | null
}

export interface DialogPayloads {
  'new-folder': { dir: string }
  rename: { path: string; name: string; assetId: string | null }
  move: { paths: string[]; fromDir: string }
  delete: { paths: string[]; names: string[] }
  import: { dir: string }
  'import-conflict': { dir: string; files: File[]; conflict: string[] }
  'save-version': { assetId: string; suggestName: string }
  restore: { assetId: string; versionId: string; versionName: string; dirty: boolean }
  'version-edit': { version: VersionInfo }
  'tag-settings': { tag: Tag }
  'template-fill': { assetId: string; relPath: string; name: string }
  'version-delete': { version: VersionInfo }
  relation: RelationDraft
  'target-picker': TargetPickerPayload
  rebind: { assetId: string; name: string; candidates: RebindCandidate[] }
  'edit-conflict': EditConflictPayload
  unsaved: { tabId: string; name: string }
  settings: null
  integrity: { report: IntegrityReport | null }
  'close-project': null
  shortcuts: null
}

const store = ref<Record<string, unknown>>({})
const serial = ref(0)

/** Re-opens the relation draft so it survives a trip through the picker. */
export const relationDraft = ref<RelationDraft | null>(null)
export function openDialog<K extends keyof DialogPayloads>(kind: K, payload: DialogPayloads[K]): void {
  store.value = { [kind as string]: payload }
  serial.value += 1
  openModal(kind as ModalKind)
}

export function readDialog<K extends keyof DialogPayloads>(kind: K): DialogPayloads[K] | null {
  return (store.value[kind as string] as DialogPayloads[K] | undefined) ?? null
}

export function closeDialog(): void {
  closeModal()
}

/** Monotonic key so re-opening the same dialog remounts it with new payload. */
export function dialogSerial(): number {
  return serial.value
}

/** Entries a context-menu action should act on: the clicked one or the selection. */
export function actionTargets(clicked: Entry | null, selected: Entry[]): Entry[] {
  if (!clicked) return selected
  if (selected.some((entry) => entry.relPath === clicked.relPath)) return selected
  return [clicked]
}
