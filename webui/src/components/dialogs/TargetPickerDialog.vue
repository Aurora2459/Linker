<script setup lang="ts">
/**
 * Target picker for relations and inline references.
 *
 * The critical choice is file-level versus a fixed version (docs/BEHAVIOR.md
 * §3): a file-level target always points at the current working file, whereas a
 * version target stays pinned. Both are searchable from the same box.
 *
 * Browse is the default: it mirrors a normal file dialog (open at the project
 * root, show what is there), so the dialog is useful the moment it appears.
 * Search remains one click away and is still the only mode that finds a file by
 * name from anywhere in the project. Both modes feed the same `choose()` path,
 * so version pinning and the detail column behave identically either way.
 */

import { computed, onMounted, ref, watch } from 'vue'
import type { AssetBrief, Entry, VersionInfo } from '@/api/types'
import * as api from '@/api/client'
import type { PickedTarget, TargetPickerPayload } from '../dialogState'
import { closeDialog } from '../dialogState'
import DialogShell from './DialogShell.vue'
import FolderPicker from '../FolderPicker.vue'
import { formatBytes, formatRelativeTime } from '@/utils/format'
import { kindGlyph } from '../assetState'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ payload: TargetPickerPayload }>()

const query = ref('')
const results = ref<AssetBrief[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const selected = ref<AssetBrief | null>(null)
const versions = ref<VersionInfo[]>([])
const versionsLoading = ref(false)
const versionId = ref<string | null>(null)
const level = ref<'file' | 'version'>('file')
const cursor = ref(0)

const mode = ref<'search' | 'browse'>('browse')
const browseDir = ref('')
const browseFiles = ref<AssetBrief[]>([])
const browseLoading = ref(false)
const browseError = ref<string | null>(null)
const browseCursor = ref(0)

let seq = 0
let browseSeq = 0
let timer: number | null = null

const canConfirm = computed(() => {
  if (!selected.value) return false
  if (level.value === 'version') return !!versionId.value
  return true
})

async function search(): Promise<void> {
  const term = query.value.trim()
  const current = ++seq
  loading.value = true
  error.value = null
  try {
    const response = await api.search(term)
    if (current !== seq) return
    results.value = response.assets ?? []
    cursor.value = 0
  } catch (cause) {
    if (current !== seq) return
    error.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
  } finally {
    if (current === seq) loading.value = false
  }
}

function schedule(): void {
  if (timer !== null) window.clearTimeout(timer)
  timer = window.setTimeout(() => {
    void search()
  }, 180)
}

async function choose(asset: AssetBrief): Promise<void> {
  selected.value = asset
  versionId.value = null
  level.value = 'file'
  if (!asset.versioned) return
  versionsLoading.value = true
  try {
    const detail = await api.getAsset(asset.id)
    versions.value = [...(detail.versions ?? [])].sort((a, b) => b.createdAt - a.createdAt)
  } catch {
    versions.value = []
  } finally {
    versionsLoading.value = false
  }
}

function confirm(): void {
  const asset = selected.value
  if (!asset) return
  const version = versions.value.find((item) => item.id === versionId.value) ?? null
  const picked: PickedTarget = {
    assetId: asset.id,
    relPath: asset.relPath,
    name: asset.name,
    kind: asset.kind,
    versionId: level.value === 'version' ? versionId.value : null,
    versionName: level.value === 'version' ? (version?.displayName ?? null) : null,
  }
  // Close first, then hand the pick back: `onPick` may open another dialog
  // (the relation editor reopens with the chosen target), and a `closeDialog()`
  // after it would immediately tear that new dialog down.
  closeDialog()
  props.payload.onPick(picked)
}

function move(delta: number): void {
  if (results.value.length === 0) return
  cursor.value = (cursor.value + delta + results.value.length) % results.value.length
}

/* ---------------- browse mode ---------------- */

/** One level's files only: a picker target is a file, never a folder. */
async function loadBrowse(dir: string): Promise<void> {
  const current = ++browseSeq
  browseLoading.value = true
  browseError.value = null
  try {
    const response = await api.listDirectory({ path: dir, sort: 'name', order: 'asc' })
    if (current !== browseSeq) return
    browseFiles.value = (response.entries ?? [])
      .filter((entry) => !entry.isDir && entry.assetId)
      .map(toBrief)
    browseCursor.value = 0
  } catch (cause) {
    if (current !== browseSeq) return
    browseFiles.value = []
    browseError.value = cause instanceof Error ? cause.message : zhCN.picker.browseError
  } finally {
    if (current === browseSeq) browseLoading.value = false
  }
}

/** A directory listing entry already carries everything AssetBrief needs. */
function toBrief(entry: Entry): AssetBrief {
  return {
    id: entry.assetId as string,
    name: entry.name,
    relPath: entry.relPath,
    kind: entry.kind,
    mime: entry.mime,
    size: entry.size,
    mtimeMs: entry.mtimeMs,
    status: entry.status ?? 'present',
    versioned: entry.versioned,
    versionCount: entry.versionCount,
    tags: entry.tags,
  }
}

function onBrowseDir(dir: string): void {
  browseDir.value = dir
  void loadBrowse(dir)
}

function setMode(next: 'search' | 'browse'): void {
  mode.value = next
  if (next === 'browse' && browseFiles.value.length === 0 && !browseLoading.value) {
    void loadBrowse(browseDir.value)
  }
}

function browseMove(delta: number): void {
  if (browseFiles.value.length === 0) return
  browseCursor.value =
    (browseCursor.value + delta + browseFiles.value.length) % browseFiles.value.length
}

function onBrowseKeydown(event: KeyboardEvent): void {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    browseMove(1)
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    browseMove(-1)
  } else if (event.key === 'Enter') {
    const entry = browseFiles.value[browseCursor.value]
    if (!entry) return
    event.preventDefault()
    void choose(entry)
  }
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    move(1)
  } else if (event.key === 'ArrowUp') {
    event.preventDefault()
    move(-1)
  } else if (event.key === 'Enter') {
    event.preventDefault()
    const pick = results.value[cursor.value]
    if (pick) void choose(pick)
  }
}

watch(query, () => schedule())

onMounted(() => {
  // Populate whichever mode is showing, so an empty box is never the first
  // thing the user sees. Browse starts at the project root, like a file dialog.
  if (mode.value === 'browse') void loadBrowse(browseDir.value)
  else void search()
})

</script>

<template>
  <DialogShell
    :title="zhCN.picker.title"
    :width="640"
    @close="closeDialog()"
  >
    <div class="segmented">
      <button
        class="seg"
        :class="{ active: mode === 'search' }"
        @click="setMode('search')"
      >
        {{ zhCN.picker.modeSearch }}
      </button>
      <button class="seg" :class="{ active: mode === 'browse' }" @click="setMode('browse')">
        {{ zhCN.picker.modeBrowse }}
      </button>
    </div>

    <div v-if="mode === 'search'" class="field">
      <input
        v-model="query"
        :placeholder="zhCN.picker.searchPlaceholder"
        autocomplete="off"
        spellcheck="false"
        @keydown="onKeydown"
      />
    </div>

    <div class="split">
      <div class="list-col" :class="{ browse: mode === 'browse' }">
        <div v-if="mode === 'browse'" class="browse-col">
          <FolderPicker :model-value="browseDir" @update:model-value="onBrowseDir" />

          <p class="browse-head">{{ zhCN.picker.browseFiles }}</p>

          <div tabindex="0" class="browse-files" @keydown="onBrowseKeydown">
            <p v-if="browseLoading" class="state">{{ zhCN.picker.browseLoading }}</p>
            <p v-else-if="browseError" class="state error">{{ browseError }}</p>
            <p v-else-if="browseFiles.length === 0" class="state">
              <span>{{ zhCN.picker.browseEmpty }}</span>
              <span class="hint">{{ zhCN.picker.browseEmptyHint }}</span>
            </p>
            <ul v-else class="list">
              <li v-for="(asset, index) in browseFiles" :key="asset.id">
                <button
                  class="row"
                  :class="{ active: index === browseCursor, chosen: selected?.id === asset.id }"
                  @click="choose(asset)"
                  @mouseenter="browseCursor = index"
                >
                  <span class="row-glyph">{{ kindGlyph(asset.kind) }}</span>
                  <span class="row-text">
                    <span class="row-name truncate">{{ asset.name }}</span>
                    <span class="row-path truncate mono">{{ asset.relPath }}</span>
                  </span>
                  <span class="row-meta mono">{{ formatBytes(asset.size) }}</span>
                </button>
              </li>
            </ul>
          </div>
        </div>

        <template v-else>
          <p v-if="loading && results.length === 0" class="state">{{ zhCN.picker.searching }}</p>
          <p v-else-if="error" class="state error">{{ error }}</p>
          <p v-else-if="results.length === 0" class="state">
            <span>{{ zhCN.picker.empty }}</span>
            <span class="hint">{{ zhCN.picker.emptyHint }}</span>
          </p>
          <ul v-else class="list">
            <li v-for="(asset, index) in results" :key="asset.id">
              <button
                class="row"
                :class="{ active: index === cursor, chosen: selected?.id === asset.id }"
                @click="choose(asset)"
                @mouseenter="cursor = index"
              >
                <span class="row-glyph">{{ kindGlyph(asset.kind) }}</span>
                <span class="row-text">
                  <span class="row-name truncate">{{ asset.name }}</span>
                  <span class="row-path truncate mono">{{ asset.relPath }}</span>
                </span>
                <span class="row-meta mono">{{ formatBytes(asset.size) }}</span>
              </button>
            </li>
          </ul>
        </template>
      </div>

      <div class="detail-col">
        <template v-if="selected">
          <h3 class="sel-name truncate" :title="selected.name">{{ selected.name }}</h3>
          <p class="sel-path truncate mono">{{ selected.relPath }}</p>

          <div class="levels">
            <button class="level" :class="{ active: level === 'file' }" @click="level = 'file'">
              <strong>{{ zhCN.picker.fileLevel }}</strong>
              <span class="hint">{{ zhCN.picker.pickFileHint }}</span>
            </button>
            <button
              class="level"
              :class="{ active: level === 'version' }"
              :disabled="!selected.versioned"
              @click="level = 'version'"
            >
              <strong>{{ zhCN.picker.versionLevel }}</strong>
              <span class="hint">{{ zhCN.picker.pickVersionHint }}</span>
            </button>
          </div>

          <div v-if="level === 'version'" class="versions">
            <p v-if="versionsLoading" class="state">{{ zhCN.picker.searching }}</p>
            <p v-else-if="versions.length === 0" class="hint">{{ zhCN.detail.versionEmpty }}</p>
            <button
              v-for="version in versions"
              :key="version.id"
              class="version"
              :class="{ active: versionId === version.id }"
              @click="versionId = version.id"
            >
              <span class="truncate">{{ version.displayName }}</span>
              <span class="version-meta mono">{{ formatRelativeTime(version.createdAt) }}</span>
            </button>
          </div>
        </template>

        <p v-else class="hint empty-hint">{{ zhCN.picker.emptyHint }}</p>
      </div>
    </div>

    <template #footer>
      <button class="btn is-ghost" @click="closeDialog()">{{ zhCN.app.cancel }}</button>
      <button class="btn is-primary" :disabled="!canConfirm" @click="confirm">
        {{ zhCN.picker.confirm }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.segmented {
  display: flex;
  gap: 1px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
}

.seg {
  flex: 1;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.seg.active {
  background: var(--bg-raised);
  color: var(--fg-strong);
  box-shadow: var(--shadow-sm);
}

.browse-col {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
  min-width: 0;
}

.browse-head {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--fg-muted);
  letter-spacing: 0.02em;
  text-transform: uppercase;
  padding: 0 var(--sp-1);
}

.browse-files {
  max-height: 160px;
  overflow: auto;
  outline: none;
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 240px;
  gap: var(--sp-3);
  min-height: 300px;
}

.list-col {
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  overflow: auto;
  max-height: 360px;
  background: var(--bg-panel-2);
}

.list-col.browse {
  max-height: 420px;
}

.list {
  list-style: none;
  margin: 0;
  padding: var(--sp-2);
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2);
  border-radius: var(--r-sm);
  text-align: left;
}

.row.active {
  background: var(--bg-hover);
}

.row.chosen {
  background: var(--bg-selected);
  box-shadow: inset 2px 0 0 var(--accent);
}

.row-glyph {
  flex: none;
  font-size: var(--fs-md);
  opacity: 0.8;
}

.row-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

.row-name {
  font-size: var(--fs-md);
  color: var(--fg);
}

.row-path {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.row-meta {
  flex: none;
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.detail-col {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}

.sel-name {
  font-size: var(--fs-md);
  font-weight: 600;
  color: var(--fg-strong);
}

.sel-path {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.levels {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin-top: var(--sp-2);
}

.level {
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  text-align: left;
  font-size: var(--fs-sm);
  color: var(--fg);
}

.level.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.level:disabled {
  opacity: 0.4;
  cursor: default;
}

.versions {
  display: flex;
  flex-direction: column;
  gap: 1px;
  margin-top: var(--sp-2);
  max-height: 180px;
  overflow: auto;
}

.version {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  font-size: var(--fs-sm);
  color: var(--fg);
  text-align: left;
}

.version:hover {
  background: var(--bg-hover);
}

.version.active {
  background: var(--bg-selected);
  color: var(--fg-strong);
}

.version-meta {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  flex: none;
}

.state {
  padding: var(--sp-4);
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.state.error {
  color: var(--danger);
}

.empty-hint {
  padding: var(--sp-4) 0;
}
</style>
