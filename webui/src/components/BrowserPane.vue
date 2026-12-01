<script setup lang="ts">
/**
 * Directory contents: breadcrumb + toolbar, then list or thumbnail grid.
 *
 * Selection and the keyboard cursor live in `stores/browser`, so switching
 * between views and re-entering a directory keeps one consistent position.
 */

import { computed, onMounted, ref } from 'vue'
import type { AssetStatus, Entry, SortKey, Tag } from '@/api/types'
import EntryList from './EntryList.vue'
import EntryGrid from './EntryGrid.vue'
import { activateEntry } from './actions'
import { openDialog } from './dialogState'
import { openContextMenu } from '@/stores/ui'
import { reportError, toastOk } from '@/stores/toast'
import { tagList, tagSwatchStyle } from '@/stores/tags'
import TagEditDialog from './dialogs/TagEditDialog.vue'
import {
  clearFilters,
  goBack,
  goForward,
  goUp,
  loadDirectory,
  refresh,
  setDropActive,
  setFilterStatus,
  setFilterTag,
  setFocusIndex,
  setSelection,
  setSort,
  toggleViewMode,
  useBrowser,
} from '@/stores/browser'
import { breadcrumbs } from '@/utils/path'
import { importFiles, readImportConflict } from '@/api/client'
import zhCN from '@/locales/zh-CN'

const emit = defineEmits<{ activate: [entry: Entry] }>()

const {
  currentDir,
  canGoBack,
  canGoForward,
  entries,
  error: browseError,
  filterStatus,
  filterTag,
  focusIndex,
  hasFilters,
  highlightTags,
  hasHighlights,
  isHighlighted,
  toggleHighlightTag,
  clearHighlightTags,
  loading,
  selectedPaths,
  sortKey,
  sortOrder,
  sortedEntries,
  viewMode,
  dropActive,
} = useBrowser()

const fileInput = ref<HTMLInputElement | null>(null)
const sortOpen = ref(false)
const filterOpen = ref(false)
/** Tag whose settings dialog is open; local state because it is toolbar-only. */
const editingTag = ref<Tag | null>(null)

function openTagSettings(tag: Tag): void {
  filterOpen.value = false
  editingTag.value = tag
}

/** Tag names for the dialog's duplicate check. */
const allTagNames = computed(() => tagList.value.map((tag) => tag.name))

/**
 * A rename or a delete would otherwise leave the toolbar filter and the
 * persisted highlight list pointing at a name that no longer exists.
 */
function onTagDone(newName: string | null): void {
  const tag = editingTag.value
  editingTag.value = null
  if (tag) onTagSaved(tag.name, newName)
}

function onTagSaved(previousName: string, newName: string | null): void {
  const renamed = newName !== null && newName !== previousName
  const removed = newName === null
  if (renamed && filterTag.value === previousName) setFilterTag(newName)
  if (removed && filterTag.value === previousName) setFilterTag(null)
  if (!renamed && !removed) return
  // The highlight list is persisted by name, so a rename or a delete has to
  // move or drop its entry too.
  if (highlightTags.value.includes(previousName)) {
    toggleHighlightTag(previousName)
    if (renamed) toggleHighlightTag(newName)
  }
}

const crumbs = computed(() => breadcrumbs(currentDir.value))
const count = computed(() => sortedEntries.value.length)

const statusOptions = computed<Array<{ value: AssetStatus | null; label: string }>>(() => [
  { value: null, label: zhCN.browser.allStatus },
  { value: 'present', label: zhCN.status.present },
  { value: 'modified', label: zhCN.status.modified },
  { value: 'missing', label: zhCN.status.missing },
])

const sortOptions = computed<Array<{ value: SortKey; label: string }>>(() => [
  { value: 'name', label: zhCN.browser.sortName },
  { value: 'mtime', label: zhCN.browser.sortMtime },
  { value: 'size', label: zhCN.browser.sortSize },
])

onMounted(() => {
  if (!currentDir.value && entries.value.length === 0) void loadDirectory('', true)
})

function onSelect(entry: Entry, event: MouseEvent): void {
  const index = sortedEntries.value.findIndex((item) => item.relPath === entry.relPath)
  if (index >= 0) setFocusIndex(index)

  if (event.ctrlKey || event.metaKey) {
    const existing = new Set(selectedPaths.value)
    if (existing.has(entry.relPath)) existing.delete(entry.relPath)
    else existing.add(entry.relPath)
    setSelection([...existing])
    return
  }
  if (event.shiftKey) {
    const anchor = sortedEntries.value.findIndex((item) => selectedPaths.value.includes(item.relPath))
    const from = anchor === -1 ? index : anchor
    const [start, end] = from <= index ? [from, index] : [index, from]
    setSelection(sortedEntries.value.slice(start, end + 1).map((item) => item.relPath))
    return
  }
  setSelection([entry.relPath])
}

function onActivate(entry: Entry): void {
  emit('activate', entry)
  activateEntry(entry)
}

function onContext(entry: Entry | null, event: MouseEvent): void {
  if (entry) {
    if (!selectedPaths.value.includes(entry.relPath)) setSelection([entry.relPath])
  } else {
    setSelection([])
  }
  openContextMenu(event.clientX, event.clientY, { entry, dir: currentDir.value })
}

function openFolder(): void {
  fileInput.value?.click()
}

async function onFilesPicked(event: Event): Promise<void> {
  const input = event.target as HTMLInputElement
  const files = Array.from(input.files ?? [])
  input.value = ''
  if (files.length === 0) return
  await importInto(files)
}

async function importInto(files: File[]): Promise<void> {
  try {
    const created = await importFiles(files, currentDir.value)
    toastOk(zhCN.dialog.importDone.replace('{n}', String(created?.length ?? files.length)))
    await refresh()
  } catch (cause) {
    // A 409 means same-name files already exist: never overwrite silently.
    const conflict = readImportConflict(cause)
    if (conflict) {
      openDialog('import-conflict', { dir: currentDir.value, files, conflict: conflict.conflict })
      return
    }
    reportError(cause)
  }
}

async function onDrop(event: DragEvent): Promise<void> {
  event.preventDefault()
  setDropActive(false)
  const files = Array.from(event.dataTransfer?.files ?? [])
  if (files.length === 0) return
  await importInto(files)
}

function onDragOver(event: DragEvent): void {
  event.preventDefault()
  setDropActive(true)
}

function onDragLeave(event: DragEvent): void {
  if (event.relatedTarget === null) setDropActive(false)
}

function selectAll(): void {
  setSelection(sortedEntries.value.map((entry) => entry.relPath))
}

function onKeyNav(event: KeyboardEvent): void {
  // The pane owns arrow/Enter for row movement, but the tag settings dialog is
  // rendered inside it, so typing there would otherwise move the selection and
  // Enter would open a file instead of submitting the dialog.
  const target = event.target as HTMLElement | null
  if (
    target &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable)
  ) {
    return
  }
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    const next = Math.min(focusIndex.value + 1, count.value - 1)
    setFocusIndex(next)
    const entry = sortedEntries.value[next]
    if (entry) setSelection([entry.relPath])
    return
  }
  if (event.key === 'ArrowUp') {
    event.preventDefault()
    const next = Math.max(focusIndex.value - 1, 0)
    setFocusIndex(next)
    const entry = sortedEntries.value[next]
    if (entry) setSelection([entry.relPath])
    return
  }
  if (event.key === 'a' && (event.ctrlKey || event.metaKey)) {
    event.preventDefault()
    selectAll()
    return
  }
  if (event.key === 'Enter') {
    const entry = sortedEntries.value[focusIndex.value]
    if (entry) {
      event.preventDefault()
      onActivate(entry)
    }
  }
}
</script>

<template>
  <section
    class="pane"
    @dragover="onDragOver"
    @dragleave="onDragLeave"
    @drop="onDrop"
    @keydown="onKeyNav"
    tabindex="0"
  >
    <!-- Breadcrumb + toolbar -->
    <div class="bar">
      <div class="nav">
        <button class="icon-btn" :title="zhCN.app.back" :disabled="!canGoBack" @click="goBack">
          ‹
        </button>
        <button class="icon-btn" :title="zhCN.app.forward" :disabled="!canGoForward" @click="goForward">
          ›
        </button>
        <button class="icon-btn" :title="zhCN.app.refresh" @click="refresh">⟳</button>
        <button class="icon-btn" :title="zhCN.tree.root" @click="goUp">↑</button>
      </div>

      <nav class="crumbs" :aria-label="zhCN.tree.title">
        <button class="crumb" @click="loadDirectory('', true)">{{ zhCN.tree.root }}</button>
        <template v-for="crumb in crumbs" :key="crumb.path">
          <span class="crumb-sep">/</span>
          <button class="crumb" @click="loadDirectory(crumb.path, true)">{{ crumb.name }}</button>
        </template>
      </nav>

      <div class="bar-actions">
        <button class="btn is-sm" @click="openFolder">{{ zhCN.menu.importFiles }}</button>
        <button class="btn is-sm" @click="openDialog('new-folder', { dir: currentDir })">
          {{ zhCN.menu.newFolder }}
        </button>

        <div class="popover-anchor">
          <!-- One popover holds both tag axes. Drawn as an actual tag outline
               rather than a font glyph: "⚗" read as alchemy, and no single
               character renders as a tag consistently across Windows fonts. -->
          <button
            class="icon-btn"
            :class="{ 'is-active': hasFilters || hasHighlights }"
            :title="zhCN.browser.filterTag"
            @click="filterOpen = !filterOpen"
          >
            <svg width="14" height="14" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
              <path
                d="M2 3.5A1.5 1.5 0 0 1 3.5 2h4.2a1.5 1.5 0 0 1 1.06.44l5.1 5.1a1.5 1.5 0 0 1 0 2.12l-4.1 4.1a1.5 1.5 0 0 1-2.12 0l-5.1-5.1A1.5 1.5 0 0 1 2 7.7z"
                fill="none"
                stroke="currentColor"
                stroke-width="1.4"
                stroke-linejoin="round"
              />
              <circle cx="5.6" cy="5.6" r="1.05" fill="currentColor" />
            </svg>
          </button>
          <div v-if="filterOpen" class="popover" @click.stop>
            <p class="popover-title">{{ zhCN.browser.filterTag }}</p>
            <button
              class="popover-item"
              :class="{ active: filterTag === null }"
              @click="setFilterTag(null)"
            >
              {{ zhCN.browser.allTags }}
            </button>
            <div v-for="tag in tagList" :key="tag.id" class="tag-row">
              <button
                class="popover-item tag-target"
                :class="{ active: filterTag === tag.name }"
                @click="setFilterTag(tag.name)"
              >
                <span class="tag-name">
                  <span class="tag-dot" :style="tagSwatchStyle(tag.name) ?? undefined" />
                  {{ tag.name }}
                </span>
                <span v-if="tag.count" class="muted mono">{{ tag.count }}</span>
              </button>
              <button
                class="tag-edit"
                :title="zhCN.dialog.tagEditTitle"
                @click="openTagSettings(tag)"
              >
                ⋯
              </button>
            </div>

            <!-- Highlighting keeps every row visible and only marks matches,
                 as opposed to filtering above, which hides the rest. -->
            <p class="popover-title">{{ zhCN.browser.highlightTag }}</p>
            <button
              v-for="tag in tagList"
              :key="`hl-${tag.id}`"
              class="popover-item"
              :class="{ active: highlightTags.includes(tag.name) }"
              @click="toggleHighlightTag(tag.name)"
            >
              <span class="tag-name">
                <span class="tag-dot" :style="tagSwatchStyle(tag.name) ?? undefined" />
                {{ tag.name }}
              </span>
            </button>
            <button
              v-if="hasHighlights"
              class="popover-item muted"
              @click="clearHighlightTags()"
            >
              {{ zhCN.browser.clearHighlight }}
            </button>

            <p class="popover-title">{{ zhCN.browser.filterStatus }}</p>
            <button
              v-for="option in statusOptions"
              :key="String(option.value)"
              class="popover-item"
              :class="{ active: filterStatus === option.value }"
              @click="setFilterStatus(option.value)"
            >
              {{ option.label }}
            </button>

            <button v-if="hasFilters" class="popover-item clear" @click="clearFilters">
              {{ zhCN.browser.clearFilters }}
            </button>
          </div>
        </div>

        <div class="popover-anchor">
          <button class="icon-btn" :title="zhCN.browser.sortBy" @click="sortOpen = !sortOpen">⇅</button>
          <div v-if="sortOpen" class="popover" @click.stop>
            <p class="popover-title">{{ zhCN.browser.sortBy }}</p>
            <button
              v-for="option in sortOptions"
              :key="option.value"
              class="popover-item"
              :class="{ active: sortKey === option.value }"
              @click="setSort(option.value)"
            >
              {{ option.label }}
              <span v-if="sortKey === option.value" class="muted mono">
                {{ sortOrder === 'asc' ? '↑' : '↓' }}
              </span>
            </button>
          </div>
        </div>

        <button
          class="icon-btn"
          :title="viewMode === 'grid' ? zhCN.browser.list : zhCN.browser.grid"
          @click="toggleViewMode"
        >
          {{ viewMode === 'grid' ? '☰' : '▦' }}
        </button>
      </div>
    </div>

    <div class="counts">
      <span>{{ zhCN.browser.itemCount.replace('{n}', String(count)) }}</span>
      <span v-if="selectedPaths.length > 0" class="muted">
        · {{ zhCN.browser.selectedCount.replace('{n}', String(selectedPaths.length)) }}
      </span>
      <span v-if="hasFilters" class="muted">· {{ zhCN.browser.clearFilters }}</span>
    </div>

    <!-- Body -->
    <div class="body" @click.self="onContext(null, $event)">
      <p v-if="loading" class="state">{{ zhCN.browser.loading }}</p>

      <div v-else-if="browseError" class="state error">
        <p>{{ browseError }}</p>
        <button class="btn is-sm" @click="refresh">{{ zhCN.app.retry }}</button>
      </div>

      <div v-else-if="sortedEntries.length === 0" class="empty-state">
        <span class="empty-title">{{ zhCN.browser.empty }}</span>
        <span class="empty-hint">{{ zhCN.browser.emptyHint }}</span>
      </div>

      <template v-else>
        <div v-if="viewMode === 'list'" class="list-wrap">
          <div class="list-head">
            <button class="th name" @click="setSort('name')">{{ zhCN.browser.name }}</button>
            <button class="th" @click="setSort('size')">{{ zhCN.browser.size }}</button>
            <button class="th" @click="setSort('mtime')">{{ zhCN.browser.mtime }}</button>
            <span class="th">{{ zhCN.browser.status }}</span>
            <span class="th center">{{ zhCN.browser.versions }}</span>
            <span class="th">{{ zhCN.browser.tags }}</span>
          </div>
          <EntryList
            :entries="sortedEntries"
            :selected-paths="selectedPaths"
            :focus-index="focusIndex"
            :highlighted="isHighlighted"
            :dim-others="hasHighlights"
            @select="onSelect"
            @activate="onActivate"
            @context="(entry, event) => onContext(entry, event)"
          />
        </div>

        <EntryGrid
          v-else
          :entries="sortedEntries"
          :selected-paths="selectedPaths"
          :focus-index="focusIndex"
          :highlighted="isHighlighted"
          :dim-others="hasHighlights"
          @select="onSelect"
          @activate="onActivate"
          @context="(entry, event) => onContext(entry, event)"
        />
      </template>
    </div>

    <div v-if="dropActive" class="drop-hint">
      {{ zhCN.browser.dropHint.replace('{dir}', currentDir || zhCN.tree.root) }}
    </div>

    <input
      ref="fileInput"
      class="sr-only"
      type="file"
      multiple
      @change="onFilesPicked"
    />

    <TagEditDialog
      v-if="editingTag"
      :key="editingTag.id"
      :tag="editingTag"
      :existing-names="allTagNames"
      @done="onTagDone"
      @close="editingTag = null"
    />
  </section>
</template>

<style scoped>
.pane {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  position: relative;
  outline: none;
}

.bar {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  height: var(--toolbar-h);
  flex: none;
  padding: 0 var(--sp-4);
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}

.nav {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  flex: none;
}

.crumbs {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  scrollbar-width: none;
}

.crumbs::-webkit-scrollbar {
  display: none;
}

.crumb {
  padding: 2px var(--sp-2);
  border-radius: var(--r-sm);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  white-space: nowrap;
}

.crumb:hover {
  background: var(--bg-hover);
  color: var(--fg-strong);
}

.crumb-sep {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}

.bar-actions {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: none;
}

.popover-anchor {
  position: relative;
}

.popover {
  position: absolute;
  top: calc(100% + 4px);
  right: 0;
  z-index: var(--z-dropdown);
  min-width: 180px;
  max-height: 340px;
  overflow: auto;
  padding: var(--sp-2);
  background: var(--bg-raised);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-md);
  box-shadow: var(--shadow-md);
  display: flex;
  flex-direction: column;
}

.popover-title {
  padding: var(--sp-2) var(--sp-3) var(--sp-1);
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.popover-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  font-size: var(--fs-md);
  color: var(--fg);
  text-align: left;
  white-space: nowrap;
}

.popover-item:hover {
  background: var(--bg-hover);
}

.popover-item.active {
  color: var(--accent);
}

.tag-row {
  display: flex;
  align-items: center;
  gap: 2px;
}

.tag-row:hover .tag-edit {
  opacity: 1;
}

/* The row keeps the whole width clickable for filtering; settings live in the
   small trailing button so a mis-click never changes the catalogue. */
.tag-target {
  flex: 1;
  min-width: 0;
}

.tag-name {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

/* The dot only gets a background when the tag has a colour; without one it is
   an invisible 8px box, so rows stay aligned instead of showing a grey swatch
   that would read as a category. */
.tag-dot {
  flex: none;
  width: 8px;
  height: 8px;
  border-radius: var(--r-pill);
}

.tag-edit {
  flex: none;
  width: 20px;
  height: 20px;
  border-radius: var(--r-sm);
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  line-height: 1;
  opacity: 0;
}

.tag-edit:hover,
.tag-edit:focus-visible {
  opacity: 1;
  background: var(--bg-hover);
  color: var(--fg-strong);
}

.popover-item.clear {
  color: var(--danger);
  border-top: 1px solid var(--border-subtle);
  margin-top: var(--sp-2);
}

.muted {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}

.counts {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: none;
  padding: var(--sp-2) var(--sp-4);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  border-bottom: 1px solid var(--border-subtle);
}

.body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  position: relative;
}

.list-wrap {
  min-width: 0;
}

.list-head {
  position: sticky;
  top: 0;
  z-index: 1;
  display: grid;
  grid-template-columns: minmax(0, 1fr) 84px 108px 92px 56px minmax(0, 160px);
  align-items: center;
  gap: var(--sp-3);
  padding: 0 var(--sp-4);
  height: 26px;
  background: var(--bg-panel-2);
  border-bottom: 1px solid var(--border);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
}

.th {
  text-align: left;
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  white-space: nowrap;
}

.th.name {
  cursor: pointer;
}

.th.center {
  text-align: center;
}

.state {
  padding: var(--sp-7);
  font-size: var(--fs-md);
  color: var(--fg-muted);
}

.state.error {
  color: var(--danger);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  align-items: flex-start;
}

.drop-hint {
  position: absolute;
  inset: var(--sp-4);
  display: flex;
  align-items: center;
  justify-content: center;
  border: 2px dashed var(--accent);
  border-radius: var(--r-lg);
  background: var(--accent-soft);
  color: var(--fg-strong);
  font-size: var(--fs-lg);
  font-weight: 500;
  pointer-events: none;
}
</style>
