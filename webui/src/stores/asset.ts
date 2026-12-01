/**
 * Detail-panel state for the currently focused asset.
 *
 * Holds the server's AssetDetail plus the version currently being *displayed*
 * (a pure view state — switching it never touches disk).
 */

import { computed, ref } from 'vue'
import * as api from '@/api/client'
import type { AssetDetail, RestoreOnDirty, VersionInfo } from '@/api/types'
import { reportError, toastOk } from './toast'
import zhCN from '@/locales/zh-CN'
import { suggestNextVersionName } from '@/utils/format'

const detail = ref<AssetDetail | null>(null)
const loading = ref(false)
const error = ref<string | null>(null)
/** null = working file; otherwise a version id. Display-only state. */
const shownVersionId = ref<string | null>(null)

let loadSeq = 0
let controller: AbortController | null = null

const shownVersion = computed<VersionInfo | null>(() => {
  if (!detail.value || !shownVersionId.value) return null
  return detail.value.versions.find((version) => version.id === shownVersionId.value) ?? null
})

const isWorkingFile = computed(() => shownVersionId.value === null)

/** Versions newest first, as the panel renders them. */
const versionsNewestFirst = computed<VersionInfo[]>(() => {
  const list = detail.value?.versions ?? []
  return [...list].sort((a, b) => b.createdAt - a.createdAt)
})

/** Suggested name for the next version, derived from the newest one. */
const suggestedVersionName = computed(() => {
  const list = versionsNewestFirst.value
  return suggestNextVersionName(list[0]?.displayName ?? null)
})

/** Displayed media URL: working file or the specific snapshot. */
const previewAssetUrl = computed(() => (detail.value ? api.mediaAssetUrl(detail.value.id) : ''))
const previewVersionUrl = computed(() =>
  shownVersionId.value ? api.mediaVersionUrl(shownVersionId.value) : '',
)

export function selectVersion(versionId: string | null): void {
  shownVersionId.value = versionId
}

export function resetDetail(): void {
  detail.value = null
  shownVersionId.value = null
  error.value = null
  loading.value = false
}

/** Loads the asset detail. Keeps the shown version if it still exists. */
export async function loadAsset(assetId: string): Promise<AssetDetail | null> {
  const seq = ++loadSeq
  controller?.abort()
  const local = new AbortController()
  controller = local

  loading.value = true
  error.value = null
  try {
    const next = await api.getAsset(assetId, local.signal)
    if (seq !== loadSeq) return null
    detail.value = next
    if (shownVersionId.value && !next.versions.some((version) => version.id === shownVersionId.value)) {
      shownVersionId.value = null
    }
    return next
  } catch (cause) {
    if (cause instanceof DOMException && cause.name === 'AbortError') return null
    if (seq !== loadSeq) return null
    detail.value = null
    error.value = cause instanceof Error ? cause.message : String(cause)
    reportError(cause)
    return null
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

/** Re-reads the open asset after any mutation (version, tag, relation…). */
export async function reloadCurrent(): Promise<void> {
  if (!detail.value) return
  await loadAsset(detail.value.id)
}

export async function createVersion(body: { displayName?: string; note?: string }): Promise<boolean> {
  if (!detail.value) return false
  try {
    const version = await api.saveNewVersion(detail.value.id, body)
    await loadAsset(detail.value.id)
    toastOk(zhCN.dialog.saveVersionSuccess.replace('{name}', version?.displayName ?? ''))
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

export async function enableVersioning(): Promise<boolean> {
  if (!detail.value) return false
  try {
    await api.enableVersioning(detail.value.id)
    await loadAsset(detail.value.id)
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

export async function setTags(tags: string[]): Promise<boolean> {
  if (!detail.value) return false
  try {
    await api.setAssetTags(detail.value.id, tags)
    await loadAsset(detail.value.id)
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

export async function restoreVersion(
  versionId: string,
  onDirty: RestoreOnDirty,
): Promise<boolean> {
  if (!detail.value) return false
  try {
    await api.restoreVersion(versionId, { onDirty })
    await loadAsset(detail.value.id)
    toastOk(zhCN.dialog.restoreSuccess)
    return true
  } catch (cause) {
    reportError(cause)
    return false
  }
}

export function useAssetDetail() {
  return {
    detail,
    loading,
    error,
    shownVersionId,
    shownVersion,
    isWorkingFile,
    versionsNewestFirst,
    suggestedVersionName,
    previewAssetUrl,
    previewVersionUrl,
    loadAsset,
    reloadCurrent,
    resetDetail,
    selectVersion,
    createVersion,
    enableVersioning,
    setTags,
    restoreVersion,
  }
}
