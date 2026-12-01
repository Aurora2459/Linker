<script setup lang="ts">
/**
 * Native directory tree with lazy loading.
 *
 * Only directories come from `api.getTree`; a node's children are fetched the
 * first time it expands, and the whole tree refreshes when the project changes
 * or the browser asks for a rescan.
 */

import { computed, onMounted, reactive, ref, watch } from 'vue'
import * as api from '@/api/client'
import type { Entry } from '@/api/types'
import { enterDirectory, useBrowser } from '@/stores/browser'
import { project } from '@/stores/project'
import { reportError } from '@/stores/toast'
import TreeNodeRow from './TreeNodeRow.vue'
import { emptyNode, type NodeState } from './treeTypes'
import zhCN from '@/locales/zh-CN'

const { currentDir } = useBrowser()

const emit = defineEmits<{ activate: [entry: Entry] }>()

const roots = ref<Entry[]>([])
const rootLoading = ref(false)
const rootError = ref<string | null>(null)
const nodes = reactive<Record<string, NodeState>>({})
/** Highlighted path = current browsing directory. */
const activePath = computed(() => currentDir.value)

function stateFor(path: string): NodeState {
  const existing = nodes[path]
  if (existing) return existing
  const fresh = emptyNode()
  nodes[path] = fresh
  return fresh
}

async function loadChildren(path: string): Promise<void> {
  const state = stateFor(path)
  if (state.loading) return
  state.loading = true
  state.error = null
  try {
    const response = await api.getTree(path)
    state.children = (response.entries ?? []).filter((entry) => entry.isDir)
    state.loaded = true
  } catch (cause) {
    state.error = cause instanceof Error ? cause.message : zhCN.tree.error
    reportError(cause, zhCN.tree.error)
  } finally {
    state.loading = false
  }
}

async function loadRoot(): Promise<void> {
  rootLoading.value = true
  rootError.value = null
  try {
    const response = await api.getTree('')
    roots.value = (response.entries ?? []).filter((entry) => entry.isDir)
  } catch (cause) {
    rootError.value = cause instanceof Error ? cause.message : zhCN.tree.error
    reportError(cause, zhCN.tree.error)
  } finally {
    rootLoading.value = false
  }
}

async function toggle(path: string): Promise<void> {
  const state = stateFor(path)
  if (state.expanded) {
    state.expanded = false
    return
  }
  state.expanded = true
  if (!state.loaded) await loadChildren(path)
}

async function onNodeClick(entry: Entry): Promise<void> {
  await enterDirectory(entry.relPath)
  emit('activate', entry)
  const state = stateFor(entry.relPath)
  if (!state.expanded) await toggle(entry.relPath)
}

async function goRoot(): Promise<void> {
  await enterDirectory('')
}

/** Expands every ancestor of the current directory so the tree follows along. */
async function revealActive(): Promise<void> {
  const segments = activePath.value.split('/').filter(Boolean)
  let acc = ''
  for (const segment of segments.slice(0, -1)) {
    acc = acc ? `${acc}/${segment}` : segment
    const state = stateFor(acc)
    if (!state.expanded) {
      state.expanded = true
      if (!state.loaded) await loadChildren(acc)
    }
  }
}

function reload(): void {
  for (const key of Object.keys(nodes)) delete nodes[key]
  void loadRoot()
}

watch(project, () => reload())
watch(activePath, () => {
  void revealActive()
})

onMounted(() => {
  void loadRoot()
  void revealActive()
})

defineExpose({ reload })
</script>

<template>
  <div class="tree">
    <header class="tree-head">
      <span class="tree-title">{{ zhCN.tree.title }}</span>
      <button class="icon-btn" :title="zhCN.app.refresh" @click="reload">
        <span class="glyph">⟳</span>
      </button>
    </header>

    <div class="tree-body">
      <p v-if="rootLoading" class="tree-state">{{ zhCN.tree.loading }}</p>

      <div v-else-if="rootError" class="tree-state error">
        <p>{{ zhCN.tree.error }}</p>
        <button class="btn is-sm" @click="reload">{{ zhCN.app.retry }}</button>
      </div>

      <template v-else>
        <button
          class="row root-row"
          :class="{ active: activePath === '' }"
          @click="goRoot"
        >
          <span class="twisty">▾</span>
          <span class="row-name truncate">{{ zhCN.tree.root }}</span>
        </button>

        <ul class="list">
          <TreeNodeRow
            v-for="entry in roots"
            :key="entry.relPath"
            :entry="entry"
            :depth="1"
            :nodes="nodes"
            :active-path="activePath"
            @toggle="toggle"
            @open="onNodeClick"
          />
        </ul>

        <p v-if="roots.length === 0" class="tree-state">{{ zhCN.tree.empty }}</p>
      </template>
    </div>
  </div>
</template>

<style scoped>
.tree {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.tree-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  height: var(--toolbar-h);
  flex: none;
  padding: 0 var(--sp-2) 0 var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
}

.tree-title {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--fg-muted);
  letter-spacing: 0.02em;
  text-transform: uppercase;
}

.glyph {
  font-size: var(--fs-lg);
  line-height: 1;
}

.tree-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-2) var(--sp-2) var(--sp-6);
}

.tree-state {
  padding: var(--sp-4);
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}

.tree-state.error {
  color: var(--danger);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  align-items: flex-start;
}

.list {
  list-style: none;
  margin: 0;
  padding: 0;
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

.row:hover {
  background: var(--bg-hover);
}

.row.active {
  background: var(--bg-selected);
  color: var(--fg-strong);
}

.root-row {
  font-weight: 500;
  margin-bottom: 2px;
}

.row-name {
  flex: 1;
  min-width: 0;
}

.twisty {
  flex: none;
  width: 14px;
  text-align: center;
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  transition: transform var(--dur) var(--ease);
}
</style>
