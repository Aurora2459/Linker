<script setup lang="ts">
/**
 * Right-hand property and management panel.
 *
 * The four file states are shown as distinct badges, and "which version am I
 * looking at" is a separate axis from "what state is the working file in", so
 * the two can never be confused (docs/BEHAVIOR.md §2, docs/UI.md §4).
 *
 * Restore is offered only for the working file's own view and always goes
 * through the `restore` dialog, because it writes bytes to disk.
 */

import { computed, ref, watch } from 'vue'
import * as api from '@/api/client'
import VersionList from './VersionList.vue'
import TagEditor from './TagEditor.vue'
import RelationPanel from './RelationPanel.vue'
import { useAssetDetail } from '@/stores/asset'
import { useBrowser } from '@/stores/browser'
import { useTabs } from '@/stores/tabs'
import { openDialog } from './dialogState'
import { openVersionTab } from './actions'
import { reportError, toastOk, toastWarn } from '@/stores/toast'
import { loadTags, tagList } from '@/stores/tags'
import { assetState, kindText } from './assetState'
import { formatBytes, formatDateTime, shortHash } from '@/utils/format'
import type { BatchFailure, BatchResult, Entry, VersionInfo } from '@/api/types'
import zhCN from '@/locales/zh-CN'

const {
  detail,
  loading,
  shownVersionId,
  shownVersion,
  versionsNewestFirst,
  selectVersion,
  suggestedVersionName,
  loadAsset,
  reloadCurrent,
} = useAssetDetail()
const { activeTab } = useTabs()
const { refresh, focusedEntry, selectedEntries } = useBrowser()

const copied = ref(false)

/**
 * Which asset the panel describes.
 *
 * Two entry points converge here (docs/UI.md §2): opening a file tab, and
 * merely selecting a row in the folder view. The folder view is the common
 * case — requiring a double-click before the panel shows anything made every
 * inspect-and-tag action cost an extra step, so selection wins when the
 * browser tab is the active surface.
 */
/**
 * The row the panel describes when the folder view is active.
 *
 * Multi-select prefers the first *indexed file*: a folder at the head of the
 * selection has no detail and no asset id, so reading [0] blindly would blank
 * the panel and hide the batch block for a perfectly valid selection.
 */
const primarySelection = computed<Entry | null>(() => {
  const selected = selectedEntries.value
  if (selected.length === 0) return focusedEntry.value
  return (
    selected.find((entry) => !entry.isDir && entry.assetId) ??
    selected.find((entry) => !entry.isDir) ??
    selected[0] ??
    null
  )
})

const panelAssetId = computed<string | null>(() => {
  if (!activeTab.value) {
    // Browser surface: follow the *selection*, not the focus ring. A click sets
    // the selection while the keyboard cursor stays put, so reading focus here
    // would describe the previously focused row instead of the clicked one.
    const primary = primarySelection.value
    return primary && !primary.isDir ? (primary.assetId ?? null) : null
  }
  return activeTab.value.assetId
})

/** True when the panel is driven by a row selection rather than an open tab. */
const fromSelection = computed(() => !activeTab.value && panelAssetId.value !== null)

const current = computed(() => {
  const id = panelAssetId.value
  if (!id || !detail.value) return null
  return detail.value.id === id ? detail.value : null
})

/** Extra rows selected in the folder view, for the multi-select hint. */
const extraSelected = computed(() => Math.max(0, selectedEntries.value.length - 1))

/* ---------------- Batch operations (API.md §7b) ---------------- */

/** Selected rows that already have an asset record the batch can act on. */
const batchIds = computed<string[]>(() =>
  selectedEntries.value
    .map((entry) => entry.assetId)
    .filter((id): id is string => typeof id === 'string' && id.length > 0),
)

/** Selected rows without an asset record (empty folders, unindexed paths). */
const batchMissing = computed(() => selectedEntries.value.length - batchIds.value.length)

/** assetId → path, so a failed item can be named instead of showing a uuid. */
const batchNames = computed<Map<string, string>>(() => {
  const map = new Map<string, string>()
  for (const entry of selectedEntries.value) {
    if (entry.assetId) map.set(entry.assetId, entry.relPath || entry.name)
  }
  return map
})

/**
 * The batch block only exists for a real multi-selection in the folder view.
 * A single row is not a batch, and while a file tab is open the panel describes
 * that tab, not the (invisible) row selection.
 */
const showBatch = computed(() => fromSelection.value && selectedEntries.value.length > 1)

const batchBusy = ref(false)
const batchFailures = ref<BatchFailure[]>([])
const tagMode = ref<'add' | 'remove' | null>(null)
const tagInput = ref('')
/** Catalogue tags ticked in the picker; free-typed names stay in `tagInput`. */
const tagPicked = ref<string[]>([])

const typedTagNames = computed<string[]>(() =>
  tagInput.value
    .split(/[,，\n]/)
    .map((name) => name.trim())
    .filter((name) => name.length > 0),
)

/** Ticked catalogue tags plus anything typed, deduplicated. */
const parsedTagNames = computed<string[]>(() => [
  ...new Set([...tagPicked.value, ...typedTagNames.value]),
])

/** Opening the palette resets it, so a new run never reuses the last names. */
function openTagPalette(mode: 'add' | 'remove'): void {
  const sameMode = tagMode.value === mode
  tagMode.value = sameMode ? null : mode
  tagInput.value = ''
  tagPicked.value = []
}

function togglePickedTag(name: string): void {
  tagPicked.value = tagPicked.value.includes(name)
    ? tagPicked.value.filter((item) => item !== name)
    : [...tagPicked.value, name]
}

/** A result from the previous selection must not describe the new one. */
watch(
  () => batchIds.value.join(','),
  () => {
    batchFailures.value = []
    tagMode.value = null
    tagInput.value = ''
    tagPicked.value = []
  },
)

function nameForAsset(assetId: string): string {
  return batchNames.value.get(assetId) ?? assetId
}

/**
 * Runs one batch call and always reports the outcome.
 *
 * Batch endpoints are not all-or-nothing (API.md §7b), so a partial result is
 * the normal case: every failed item is kept for the list below and a warning
 * toast says the run was partial. Nothing is silently dropped.
 */
async function applyBatch(
  run: () => Promise<BatchResult>,
  opts: { refreshTags?: boolean } = {},
): Promise<void> {
  if (batchBusy.value) return
  batchBusy.value = true
  batchFailures.value = []
  try {
    const result = await run()
    const failed = result.failed ?? []
    const okCount = result.ok?.length ?? 0
    // A tag batch may have created or reused names the palette does not know
    // yet; without the reload a new tag's chip would keep the theme default.
    if (opts.refreshTags) await loadTags(true)
    // Relist before showing the result: a refresh can re-run the selection
    // watcher, and assigning the failures afterwards keeps them on screen.
    await refresh()
    await reloadCurrent()
    batchFailures.value = failed
    if (failed.length === 0) {
      toastOk(zhCN.detail.batchAllOk.replace('{n}', String(okCount)))
    } else {
      toastWarn(
        zhCN.toast.batchPartial.replace('{ok}', String(okCount)).replace('{failed}', String(failed.length)),
      )
    }
  } catch (cause) {
    reportError(cause)
  } finally {
    batchBusy.value = false
  }
}

function batchEnableVersioning(): void {
  if (batchIds.value.length === 0) return
  void applyBatch(() => api.batchEnableVersioning([...batchIds.value]))
}

function batchApplyTags(mode: 'add' | 'remove'): void {
  const names = parsedTagNames.value
  if (names.length === 0 || batchIds.value.length === 0) return
  const assetIds = [...batchIds.value]
  tagMode.value = null
  tagInput.value = ''
  tagPicked.value = []
  void applyBatch(
    () =>
      mode === 'add'
        ? api.batchTags({ assetIds, add: names })
        : api.batchTags({ assetIds, remove: names }),
    { refreshTags: true },
  )
}

// A selected row can differ from whatever the panel last loaded (tab switch,
// external navigation, or a refresh after a mutation). Pull its detail in.
watch(panelAssetId, (id) => {
  if (!id) return
  if (detail.value?.id === id) return
  selectVersion(null)
  void loadAsset(id)
})

const state = computed(() => {
  if (!current.value) return null
  return assetState({ versioned: current.value.versioned, status: current.value.status })
})

const shownIsWorking = computed(() => shownVersionId.value === null)

/** The working file differs from its newest saved version. */
const dirty = computed(() => current.value?.dirtyVsBaseline ?? false)

const missing = computed(() => current.value?.status === 'missing')

async function copyPath(): Promise<void> {
  if (!current.value) return
  try {
    await navigator.clipboard.writeText(current.value.relPath)
    copied.value = true
    window.setTimeout(() => {
      copied.value = false
    }, 1400)
  } catch (cause) {
    reportError(cause, zhCN.toast.clipboardFailed)
  }
}

async function copyHash(): Promise<void> {
  if (!current.value?.contentHash) return
  try {
    await navigator.clipboard.writeText(current.value.contentHash)
    copied.value = true
    window.setTimeout(() => {
      copied.value = false
    }, 1400)
  } catch (cause) {
    reportError(cause, zhCN.toast.clipboardFailed)
  }
}

function openSaveVersion(): void {
  if (!current.value) return
  openDialog('save-version', {
    assetId: current.value.id,
    suggestName: suggestedVersionName.value,
  })
}

/** View a version: pure view state, never a disk write. */
function viewVersion(version: VersionInfo | null): void {
  if (!current.value) return
  selectVersion(version?.id ?? null)
  if (version && activeTab.value) {
    openVersionTab({
      assetId: current.value.id,
      relPath: current.value.relPath,
      name: current.value.name,
      kind: current.value.kind,
      versionId: version.id,
      versionName: version.displayName,
    })
  }
}

/** Restore: always a dialog, because it overwrites the working file. */
function askRestore(version: VersionInfo): void {
  if (!current.value) return
  openDialog('restore', {
    assetId: current.value.id,
    versionId: version.id,
    versionName: version.displayName,
    dirty: dirty.value,
  })
}

function askEditMeta(version: VersionInfo): void {
  openDialog('version-edit', { version })
}

function askDeleteVersion(version: VersionInfo): void {
  openDialog('version-delete', { version })
}

async function openExternal(): Promise<void> {
  if (!current.value) return
  try {
    await api.openExternal({ assetId: current.value.id })
  } catch (cause) {
    reportError(cause, zhCN.toast.openExternalFailed)
  }
}

async function reveal(): Promise<void> {
  if (!current.value) return
  try {
    await api.revealInFolder({ assetId: current.value.id })
  } catch (cause) {
    reportError(cause)
  }
}

async function enableVersioning(): Promise<void> {
  if (!current.value) return
  try {
    await api.enableVersioning(current.value.id)
    toastOk(zhCN.toast.saved)
    await refresh()
  } catch (cause) {
    reportError(cause)
  }
}

async function reload(): Promise<void> {
  if (!current.value) return
  await loadAsset(current.value.id)
}
</script>

<template>
  <div class="detail">
    <header class="head">
      <h2 class="head-title">{{ zhCN.detail.title }}</h2>
      <button class="icon-btn" :title="zhCN.detail.refresh" :disabled="!current" @click="reload">⟳</button>
    </header>

    <div class="body">
      <p v-if="loading && !current" class="state">{{ zhCN.detail.loading }}</p>

      <div v-else-if="!current" class="empty-state">
        <span class="empty-title">{{ zhCN.detail.empty }}</span>
        <span class="empty-hint">{{ zhCN.detail.emptyHint }}</span>
      </div>

      <template v-else>
        <!-- multi-select hint: the panel describes only the first selected row -->
        <p v-if="fromSelection && extraSelected > 0" class="multi-hint" :title="zhCN.detail.selectedExtraHint">
          {{ zhCN.detail.selectedExtra.replace('{n}', String(extraSelected)) }}
        </p>
        <!-- identity -->
        <section class="block identity">
          <h3 class="file-name" :title="current.name">{{ current.name }}</h3>
          <button class="path-row" :title="zhCN.menu.copyPath" @click="copyPath">
            <span class="truncate mono">{{ current.relPath || zhCN.tree.root }}</span>
            <span class="copy-hint">{{ copied ? zhCN.app.copied : zhCN.app.copy }}</span>
          </button>

          <div class="badges">
            <span v-if="state" class="badge" :class="`tone-${state.tone}`">{{ state.label }}</span>
            <span v-if="!current.versioned" class="badge tone-muted">{{ zhCN.status.noVersion }}</span>
            <span v-if="dirty" class="badge tone-warn">{{ zhCN.status.modified }}</span>
            <span class="badge tone-muted">{{ kindText(current.kind) }}</span>
            <span v-if="current.previewable" class="badge tone-info">{{ zhCN.detail.previewable }}</span>
            <span v-else class="badge tone-muted">{{ zhCN.detail.notPreviewable }}</span>
          </div>

          <p v-if="state" class="hint">{{ state.hint }}</p>
        </section>

        <!-- batch operations: only for a genuine multi-selection (API.md §7b) -->
        <section v-if="showBatch" class="block">
          <div class="batch-head">
            <h3 class="section-title">{{ zhCN.detail.batchTitle }}</h3>
            <span class="badge tone-accent">
              {{ zhCN.detail.batchSelected.replace('{n}', String(selectedEntries.length)) }}
            </span>
          </div>
          <p class="hint">{{ zhCN.detail.batchHint }}</p>

          <p v-if="batchMissing > 0" class="hint warn-text">
            {{ zhCN.detail.batchNoAsset.replace('{n}', String(batchMissing)) }}
          </p>

          <div class="row">
            <button
              class="btn is-sm is-primary"
              :disabled="batchBusy || batchIds.length === 0"
              @click="batchEnableVersioning"
            >
              <span v-if="batchBusy" class="spinner" />
              {{ zhCN.detail.batchEnableVersioning }}
            </button>
            <button
              class="btn is-sm"
              :disabled="batchBusy || batchIds.length === 0"
              @click="openTagPalette('add')"
            >
              {{ zhCN.detail.batchAddTags }}
            </button>
            <button
              class="btn is-sm"
              :disabled="batchBusy || batchIds.length === 0"
              @click="openTagPalette('remove')"
            >
              {{ zhCN.detail.batchRemoveTags }}
            </button>
          </div>

          <div v-if="tagMode" class="batch-tags">
            <p class="hint">
              {{
                (tagMode === 'add' ? zhCN.detail.batchTagAddHint : zhCN.detail.batchTagRemoveHint)
                  .replace('{n}', String(batchIds.length))
              }}
            </p>
            <div v-if="tagList.length > 0" class="tag-picks">
              <button
                v-for="item in tagList"
                :key="item.id"
                class="chip tag-pick"
                :class="{ active: tagPicked.includes(item.name) }"
                :disabled="batchBusy"
                @click="togglePickedTag(item.name)"
              >
                {{ item.name }}
              </button>
            </div>
            <input
              v-model="tagInput"
              type="text"
              :placeholder="zhCN.detail.batchTagPlaceholder"
              :disabled="batchBusy"
              autocomplete="off"
            />
            <div class="row">
              <button
                class="btn is-sm is-primary"
                :disabled="batchBusy || parsedTagNames.length === 0"
                @click="batchApplyTags(tagMode)"
              >
                <span v-if="batchBusy" class="spinner" />
                {{ zhCN.detail.batchRun }}
              </button>
              <button class="btn is-sm is-ghost" :disabled="batchBusy" @click="tagMode = null">
                {{ zhCN.app.cancel }}
              </button>
            </div>
            <p v-if="parsedTagNames.length === 0" class="hint">{{ zhCN.detail.batchTagEmpty }}</p>
          </div>

          <!-- Failures are never swallowed: each one names the file and the reason. -->
          <div v-if="batchFailures.length > 0" class="batch-failed">
            <strong class="batch-failed-title">
              {{ zhCN.detail.batchFailedTitle.replace('{n}', String(batchFailures.length)) }}
            </strong>
            <p class="hint">{{ zhCN.detail.batchFailedHint }}</p>
            <ul class="failed-list">
              <li v-for="failure in batchFailures" :key="failure.assetId" class="failed-item">
                <span class="failed-name truncate" :title="nameForAsset(failure.assetId)">
                  {{ nameForAsset(failure.assetId) }}
                </span>
                <span class="failed-reason">
                  <span class="mono">{{ failure.code }}</span>
                  <span v-if="failure.message"> · {{ failure.message }}</span>
                </span>
              </li>
            </ul>
          </div>
        </section>

        <!-- missing / unversioned actions -->
        <section v-if="missing" class="block warn-block">
          <strong class="warn-title">{{ zhCN.detail.missingWarning }}</strong>
          <p class="hint">{{ zhCN.detail.missingBody }}</p>
          <div class="row">
            <button
              class="btn is-sm"
              @click="
                openDialog('rebind', {
                  assetId: current.id,
                  name: current.name,
                  candidates: current.rebindCandidates,
                })
              "
            >
              {{ zhCN.detail.rebind }}
            </button>
            <button class="btn is-sm" @click="reveal">{{ zhCN.detail.reveal }}</button>
          </div>
        </section>

        <section v-if="current.rebindCandidates.length > 0" class="block warn-block">
          <strong class="warn-title">{{ zhCN.detail.rebindCandidates }}</strong>
          <p class="hint">{{ zhCN.detail.rebindCandidatesHint }}</p>
          <ul class="candidates">
            <li v-for="candidate in current.rebindCandidates" :key="candidate.id" class="candidate">
              <span class="truncate mono">{{ candidate.relPath }}</span>
              <span class="hint">{{ candidate.reason }}</span>
            </li>
          </ul>
        </section>

        <section v-if="!current.versioned" class="block info-block">
          <strong class="info-title">{{ zhCN.detail.unversionedTitle }}</strong>
          <p class="hint">{{ zhCN.detail.unversionedBody }}</p>
          <button class="btn is-sm is-primary" @click="enableVersioning">
            {{ zhCN.detail.enableVersioning }}
          </button>
        </section>

        <!-- which object is being shown -->
        <section class="block">
          <div class="shown-row">
            <span class="label">{{ zhCN.detail.shownVersion }}</span>
            <span class="value">
              <span v-if="shownIsWorking" class="badge tone-accent">{{ zhCN.detail.working }}</span>
              <span v-else class="badge tone-warn">
                {{ zhCN.app.version }} {{ shownVersion?.displayName ?? '' }}
              </span>
            </span>
          </div>
          <p class="hint">{{ shownIsWorking ? zhCN.detail.workingHint : zhCN.detail.versionHint }}</p>

          <button
            v-if="current.versioned"
            class="btn is-sm is-primary full"
            @click="openSaveVersion"
          >
            {{ zhCN.detail.saveVersion }}
          </button>
        </section>

        <!-- metadata -->
        <section class="block">
          <dl class="facts">
            <div class="fact">
              <dt>{{ zhCN.detail.size }}</dt>
              <dd class="mono">{{ formatBytes(current.size) }}</dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.mime }}</dt>
              <dd class="truncate mono">{{ current.mime ?? zhCN.app.unknown }}</dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.mtime }}</dt>
              <dd class="mono">{{ formatDateTime(current.mtimeMs) }}</dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.baseline }}</dt>
              <dd>
                <span v-if="current.baseline" class="badge tone-muted">
                  {{ current.baseline.displayName }}
                </span>
                <span v-else class="muted">{{ zhCN.status.noVersion }}</span>
              </dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.hash }}</dt>
              <dd>
                <button class="hash mono" :title="zhCN.detail.copyHash" @click="copyHash">
                  {{ shortHash(current.contentHash) }}
                </button>
              </dd>
            </div>
          </dl>

          <div class="row">
            <button class="btn is-sm" @click="openExternal">{{ zhCN.detail.openExternal }}</button>
            <button class="btn is-sm" @click="reveal">{{ zhCN.detail.reveal }}</button>
          </div>
        </section>

        <!-- versions -->
        <section class="block">
          <VersionList
            :versions="versionsNewestFirst"
            :shown-version-id="shownVersionId"
            :dirty="dirty"
            :read-only="!!activeTab?.readOnly"
            @view="viewVersion"
            @restore="askRestore"
            @edit-meta="askEditMeta"
            @remove="askDeleteVersion"
          />
        </section>

        <!-- tags -->
        <section class="block">
          <h3 class="section-title">{{ zhCN.detail.tags }}</h3>
          <TagEditor :tags="current.tags" :disabled="!!activeTab?.readOnly" />
        </section>

        <!-- relations -->
        <section class="block">
          <h3 class="section-title">{{ zhCN.detail.relations }}</h3>
          <RelationPanel
            :bundle="current.relations"
            :inline-bundle="current.inlineRefs"
            :asset-id="current.id"
            :version-id="shownVersionId"
            :version-name="shownVersion?.displayName ?? null"
            :disabled="!!activeTab?.readOnly"
          />
        </section>
      </template>
    </div>
  </div>
</template>

<style scoped>
.detail {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.multi-hint {
  margin: 0;
  padding: var(--sp-2) var(--sp-4);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  background: var(--bg-subtle, transparent);
  border-bottom: 1px solid var(--border-subtle);
}

.batch-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
}

.batch-tags {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  border: 1px solid var(--border-subtle);
}

.tag-picks {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
  max-height: 120px;
  overflow: auto;
}

/* Unpicked tags stay legible but recede; a picked one takes the accent tint so
   the run's target set is readable at a glance. */
.tag-pick {
  border: 1px solid transparent;
  color: var(--fg-muted);
}

.tag-pick.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.batch-tags input {
  width: 100%;
  height: 26px;
}

/* Failure list: the batch contract reports partial success, so this block is
   the only place the user sees which files were skipped and why. */
.batch-failed {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border-radius: var(--r-md);
  background: var(--danger-soft);
  border: 1px solid var(--danger);
}

.batch-failed-title {
  font-size: var(--fs-sm);
  color: var(--danger);
}

.failed-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  max-height: 220px;
  overflow: auto;
}

.failed-item {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: var(--sp-2);
  border-radius: var(--r-sm);
  background: var(--bg-panel);
  font-size: var(--fs-xs);
}

.failed-name {
  color: var(--fg-strong);
}

.failed-reason {
  color: var(--fg-muted);
  word-break: break-word;
}

.warn-text {
  color: var(--warn);
}

.head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: var(--toolbar-h);
  flex: none;
  padding: 0 var(--sp-2) 0 var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
}

.head-title {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.03em;
}

.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: var(--sp-5);
}

.block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
}

.block:last-child {
  border-bottom: none;
  padding-bottom: 0;
}

.identity {
  gap: var(--sp-3);
}

.file-name {
  font-size: var(--fs-lg);
  font-weight: 600;
  color: var(--fg-strong);
  line-height: var(--lh-tight);
  word-break: break-word;
}

.path-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2);
  border-radius: var(--r-sm);
  background: var(--bg-panel-2);
  border: 1px solid var(--border-subtle);
  text-align: left;
  font-size: var(--fs-xs);
  color: var(--fg-muted);
}

.path-row:hover {
  border-color: var(--border-strong);
  color: var(--fg);
}

.copy-hint {
  flex: none;
  font-size: var(--fs-xs);
  color: var(--accent);
  opacity: 0;
}

.path-row:hover .copy-hint {
  opacity: 1;
}

.badges {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-1);
}

.warn-block {
  padding: var(--sp-3);
  border-radius: var(--r-md);
  background: var(--warn-soft);
  border: 1px solid var(--warn);
}

.warn-title {
  font-size: var(--fs-sm);
  color: var(--warn);
}

.info-block {
  padding: var(--sp-3);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  border: 1px solid var(--border);
}

.info-title {
  font-size: var(--fs-sm);
  color: var(--fg-strong);
}

.candidates {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.candidate {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: var(--sp-2);
  border-radius: var(--r-sm);
  background: var(--bg-panel);
  font-size: var(--fs-xs);
}

.shown-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
}

.label {
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.value {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.facts {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: 0;
}

.fact {
  display: grid;
  grid-template-columns: 76px minmax(0, 1fr);
  gap: var(--sp-3);
  align-items: baseline;
}

.fact dt {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.fact dd {
  margin: 0;
  font-size: var(--fs-sm);
  color: var(--fg);
  min-width: 0;
}

.hash {
  font-size: var(--fs-xs);
  color: var(--fg-link);
  border-bottom: 1px dotted var(--border-strong);
}

.row {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.full {
  width: 100%;
  margin-top: var(--sp-1);
}

.section-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.muted {
  color: var(--fg-faint);
  font-size: var(--fs-sm);
}

.state {
  padding: var(--sp-5);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}
</style>
