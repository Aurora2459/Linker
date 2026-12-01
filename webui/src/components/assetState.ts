/**
 * The four file states the UI must keep visually distinct
 * (docs/BEHAVIOR.md §2, docs/UI.md §4):
 *
 *  - history/present  : working file matches the newest baseline version
 *  - modified         : working file changed and is not saved as a version yet
 *  - unversioned      : the file has no version tracking at all
 *  - missing          : the working file is gone from disk (history survives)
 */

import type { AssetKind, AssetStatus } from '@/api/types'
import zhCN from '@/locales/zh-CN'

export type StateTone = 'ok' | 'warn' | 'danger' | 'muted'
export type AssetStateKey = 'present' | 'modified' | 'missing' | 'unversioned'

export interface AssetStateInfo {
  key: AssetStateKey
  label: string
  hint: string
  tone: StateTone
}

/** Resolves the display state of an entry or asset detail. */
export function assetState(input: {
  versioned: boolean
  status: AssetStatus | null
}): AssetStateInfo {
  if (input.status === 'missing') {
    return {
      key: 'missing',
      label: zhCN.status.missing,
      hint: zhCN.status.missingHint,
      tone: 'danger',
    }
  }
  if (!input.versioned) {
    return {
      key: 'unversioned',
      label: zhCN.status.unversioned,
      hint: zhCN.status.unversionedHint,
      tone: 'muted',
    }
  }
  if (input.status === 'modified') {
    return {
      key: 'modified',
      label: zhCN.status.modified,
      hint: zhCN.status.modifiedHint,
      tone: 'warn',
    }
  }
  return {
    key: 'present',
    label: zhCN.status.present,
    hint: zhCN.status.presentHint,
    tone: 'ok',
  }
}

/** Compact glyph used by the grid placeholder and the tree rows. */
export function kindGlyph(kind: AssetKind): string {
  switch (kind) {
    case 'image':
      return '🖼'
    case 'video':
      return '🎬'
    case 'audio':
      return '🎵'
    case 'markdown':
      return '📝'
    case 'text':
      return '📄'
    case 'dir':
      return '📁'
    default:
      return '📦'
  }
}

/** Locale label for a kind chip. */
export function kindText(kind: AssetKind): string {
  switch (kind) {
    case 'image':
      return zhCN.preview.image
    case 'video':
      return zhCN.preview.video
    case 'audio':
      return zhCN.preview.audio
    case 'markdown':
      return zhCN.preview.markdown
    case 'text':
      return zhCN.preview.text
    case 'dir':
      return zhCN.tree.title
    default:
      return zhCN.preview.other
  }
}

/** Locale label for a status filter option. */
export function statusText(status: AssetStatus): string {
  return assetState({ versioned: true, status }).label
}
