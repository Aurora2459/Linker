<script setup lang="ts">
/**
 * Single-column directory browser shared by "move to" and the relation target
 * picker.
 *
 * Only one level is fetched at a time through `api.getTree`, so opening the
 * picker on a large project costs one directory read, not a full tree walk.
 * Navigating into a directory *is* the selection: the chosen target is always
 * the directory currently shown.
 */

import { computed, onBeforeUnmount, onMounted, ref, useTemplateRef, watch } from 'vue'
import * as api from '@/api/client'
import type { Entry } from '@/api/types'
import { breadcrumbs, dirname, joinRel, normalizeRelPath } from '@/utils/path'
import { kindGlyph } from './assetState'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ modelValue: string }>()
const emit = defineEmits<{ 'update:modelValue': [value: string] }>()

const cwd = ref(normalizeRelPath(props.modelValue))
const dirs = ref<Entry[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const cursor = ref(0)

const creating = ref(false)
const newName = ref('')
const creatingBusy = ref(false)
const createError = ref<string | null>(null)

const listEl = useTemplateRef<HTMLDivElement>('listEl')

const crumbs = computed(() => [{ name: zhCN.tree.root, path: '' }, ...breadcrumbs(cwd.value)])
const atRoot = computed(() => cwd.value === '')
const dirGlyph = kindGlyph('dir')

let seq = 0
let syncTimer: number | null = null

async function load(): Promise<void> {
  const current = ++seq
  loading.value = true
  error.value = null
  try {
    const response = await api.getTree(cwd.value)
    if (current !== seq) return
    dirs.value = (response.entries ?? [])
      // The server already hides its own admin directory; never show one here.
      .filter((entry) => entry.isDir && entry.name !== '.linker')
      .sort((a, b) => a.name.localeCompare(b.name, 'zh-Hans-CN', { numeric: true }))
    cursor.value = 0
  } catch (cause) {
    if (current !== seq) return
    dirs.value = []
    error.value = cause instanceof Error ? cause.message : zhCN.folderPicker.error
  } finally {
    if (current === seq) loading.value = false
  }
}

function go(path: string): void {
  const next = normalizeRelPath(path)
  creating.value = false
  createError.value = null
  if (next === cwd.value) {
    emit('update:modelValue', next)
    if (!loading.value) void load()
    return
  }
  cwd.value = next
  emit('update:modelValue', next)
  void load()
}

function goUp(): void {
  if (atRoot.value) return
  go(dirname(cwd.value))
}

function startCreate(): void {
  creating.value = true
  newName.value = ''
  createError.value = null
}

/** A folder name is one segment: separators and dot-only names are refused. */
function folderNameProblem(name: string): string | null {
  if (!name) return zhCN.folderPicker.nameRequired
  if (/[\\/]/.test(name)) return zhCN.folderPicker.nameSeparator
  if (name === '.' || name === '..') return zhCN.folderPicker.nameSeparator
  return null
}

async function createFolder(): Promise<void> {
  if (creatingBusy.value) return
  const name = newName.value.trim()
  const problem = folderNameProblem(name)
  if (problem) {
    createError.value = problem
    return
  }
  creatingBusy.value = true
  createError.value = null
  try {
    await api.makeDir(joinRel(cwd.value, name))
    creating.value = false
    newName.value = ''
    await load()
    const created = dirs.value.findIndex((entry) => entry.name === name)
    if (created >= 0) cursor.value = created
  } catch (cause) {
    createError.value = cause instanceof Error ? cause.message : zhCN.folderPicker.error
  } finally {
    creatingBusy.value = false
  }
}

function onKeydown(event: KeyboardEvent): void {
  const node = event.target as HTMLElement | null
  const typing = node?.tagName === 'INPUT' || node?.tagName === 'TEXTAREA'

  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    if (dirs.value.length === 0) return
    event.preventDefault()
    const delta = event.key === 'ArrowDown' ? 1 : -1
    cursor.value = (cursor.value + delta + dirs.value.length) % dirs.value.length
    return
  }
  if (typing) return

  if (event.key === 'Enter') {
    const entry = dirs.value[cursor.value]
    if (!entry) return
    event.preventDefault()
    go(entry.relPath)
    return
  }
  if (event.key === 'Backspace' || event.key === 'ArrowLeft') {
    if (atRoot.value) return
    event.preventDefault()
    goUp()
  }
}

/** External changes (manual path entry) re-root the browser, debounced. */
watch(
  () => props.modelValue,
  (value) => {
    const next = normalizeRelPath(value)
    if (next === cwd.value) return
    if (syncTimer !== null) window.clearTimeout(syncTimer)
    syncTimer = window.setTimeout(() => {
      syncTimer = null
      cwd.value = next
      void load()
    }, 300)
  },
)

onMounted(() => {
  void load()
  listEl.value?.focus()
})

onBeforeUnmount(() => {
  if (syncTimer !== null) window.clearTimeout(syncTimer)
  seq += 1
})
</script>

<template>
  <div class="picker" @keydown="onKeydown">
    <div class="bar">
      <nav class="crumbs" :title="cwd || zhCN.tree.root">
        <span v-for="(crumb, index) in crumbs" :key="crumb.path || 'root'" class="crumb-item">
          <span v-if="index > 0" class="sep">/</span>
          <button
            class="crumb"
            :class="{ current: index === crumbs.length - 1 }"
            @click="go(crumb.path)"
          >
            {{ crumb.name }}
          </button>
        </span>
      </nav>
      <button class="icon-btn" :title="zhCN.folderPicker.up" :disabled="atRoot" @click="goUp">
        <span class="glyph">↑</span>
      </button>
    </div>

    <p class="current">
      <span class="current-label">{{ zhCN.folderPicker.current }}</span>
      <span class="current-path mono truncate">{{ cwd || zhCN.tree.root }}</span>
    </p>

    <div ref="listEl" class="list-wrap" tabindex="0" data-autofocus>
      <p v-if="loading" class="state">{{ zhCN.folderPicker.loading }}</p>

      <div v-else-if="error" class="state error">
        <p>{{ zhCN.folderPicker.error }}</p>
        <button class="btn is-sm" @click="load">{{ zhCN.app.retry }}</button>
      </div>

      <p v-else-if="dirs.length === 0" class="state">
        <span>{{ zhCN.folderPicker.empty }}</span>
        <span class="hint">{{ zhCN.folderPicker.emptyHint }}</span>
      </p>

      <ul v-else class="list">
        <li v-for="(entry, index) in dirs" :key="entry.relPath">
          <button
            class="row"
            :class="{ active: index === cursor }"
            @click="go(entry.relPath)"
            @mouseenter="cursor = index"
          >
            <span class="row-glyph">{{ dirGlyph }}</span>
            <span class="row-name truncate">{{ entry.name }}</span>
          </button>
        </li>
      </ul>
    </div>

    <div class="create">
      <button v-if="!creating" class="btn is-ghost is-sm" @click="startCreate">
        ＋ {{ zhCN.menu.newFolder }}
      </button>

      <template v-else>
        <input
          v-model="newName"
          :placeholder="zhCN.dialog.newFolderPlaceholder"
          autocomplete="off"
          spellcheck="false"
          @keydown.enter.prevent="createFolder"
        />
        <button class="btn is-primary is-sm" :disabled="creatingBusy" @click="createFolder">
          <span v-if="creatingBusy" class="spinner" />
          {{ zhCN.folderPicker.create }}
        </button>
        <button class="btn is-ghost is-sm" :disabled="creatingBusy" @click="creating = false">
          {{ zhCN.app.cancel }}
        </button>
      </template>

      <p v-if="createError" class="create-error">{{ createError }}</p>
    </div>
  </div>
</template>

<style scoped>
.picker {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}

.bar {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
}

.crumbs {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 2px;
  font-size: var(--fs-sm);
}

.crumb-item {
  display: inline-flex;
  align-items: center;
  gap: 2px;
}

.sep {
  color: var(--fg-faint);
}

.crumb {
  padding: 1px var(--sp-2);
  border-radius: var(--r-sm);
  color: var(--fg-muted);
  font-size: var(--fs-sm);
}

.crumb:hover {
  background: var(--bg-hover);
  color: var(--fg-strong);
}

.crumb.current {
  color: var(--fg-strong);
  font-weight: 600;
}

.glyph {
  font-size: var(--fs-lg);
  line-height: 1;
}

.current {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-input);
  min-width: 0;
}

.current-label {
  flex: none;
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.current-path {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--fg-strong);
}

.list-wrap {
  max-height: 176px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  outline: none;
}

.list-wrap:focus-visible {
  box-shadow: var(--focus-ring);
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
  height: 24px;
  padding: 0 var(--sp-2);
  border-radius: var(--r-sm);
  text-align: left;
  color: var(--fg);
  font-size: var(--fs-md);
}

.row.active {
  background: var(--bg-hover);
}

.row-glyph {
  flex: none;
  opacity: 0.8;
}

.row-name {
  flex: 1;
  min-width: 0;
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
  align-items: flex-start;
}

.create {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.create input {
  flex: 1;
  min-width: 120px;
}

.create-error {
  flex-basis: 100%;
  font-size: var(--fs-xs);
  color: var(--danger);
}
</style>
