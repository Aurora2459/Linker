<script setup lang="ts">
/**
 * Global search palette (Ctrl/Cmd+K). Results come from `api.search`, which
 * matches names, paths and tags; selecting one opens the working file.
 */

import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import type { AssetBrief, Tag } from '@/api/types'
import * as api from '@/api/client'
import { activateTab, openTab } from '@/stores/tabs'
import { loadAsset } from '@/stores/asset'
import { closeSearch, useUi } from '@/stores/ui'
import { reportError } from '@/stores/toast'
import { formatBytes } from '@/utils/format'
import { kindGlyph } from './assetState'
import zhCN from '@/locales/zh-CN'

const { searchOpen } = useUi()

const query = ref('')
const assets = ref<AssetBrief[]>([])
const tags = ref<Tag[]>([])
const loading = ref(false)
const error = ref<string | null>(null)
const cursor = ref(0)
const input = ref<HTMLInputElement | null>(null)

let seq = 0
let timer: number | null = null

const hasQuery = computed(() => query.value.trim().length > 0)
const results = computed(() => assets.value)
const isEmpty = computed(() => hasQuery.value && !loading.value && results.value.length === 0)

async function run(): Promise<void> {
  const term = query.value.trim()
  if (!term) {
    assets.value = []
    tags.value = []
    return
  }
  const current = ++seq
  loading.value = true
  error.value = null
  try {
    const response = await api.search(term)
    if (current !== seq) return
    assets.value = response.assets ?? []
    tags.value = response.tags ?? []
    cursor.value = 0
  } catch (cause) {
    if (current !== seq) return
    error.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    if (current === seq) loading.value = false
  }
}

function schedule(): void {
  if (timer !== null) window.clearTimeout(timer)
  timer = window.setTimeout(() => {
    void run()
  }, 180)
}

function open(asset: AssetBrief): void {
  const tab = openTab({
    assetId: asset.id,
    relPath: asset.relPath,
    name: asset.name,
    kind: asset.kind,
  })
  activateTab(tab.id)
  void loadAsset(asset.id)
  closeSearch()
}

function move(delta: number): void {
  if (results.value.length === 0) return
  cursor.value = (cursor.value + delta + results.value.length) % results.value.length
}

function onKeydown(event: KeyboardEvent): void {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    move(1)
    return
  }
  if (event.key === 'ArrowUp') {
    event.preventDefault()
    move(-1)
    return
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    const pick = results.value[cursor.value]
    if (pick) open(pick)
    return
  }
  if (event.key === 'Escape') {
    event.preventDefault()
    event.stopPropagation()
    closeSearch()
  }
}

function applyTag(tag: Tag): void {
  query.value = tag.name
  void run()
}

watch(query, () => schedule())

watch(searchOpen, (value) => {
  if (!value) {
    query.value = ''
    assets.value = []
    tags.value = []
    cursor.value = 0
    return
  }
  requestAnimationFrame(() => input.value?.focus())
})

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  if (timer !== null) window.clearTimeout(timer)
})
</script>

<template>
  <div v-if="searchOpen" class="overlay" @mousedown.self="closeSearch">
    <div class="palette" role="dialog" aria-modal="true">
      <header class="search-head">
        <span class="glyph">⌕</span>
        <input
          ref="input"
          v-model="query"
          class="search-input"
          :placeholder="zhCN.app.searchPlaceholder"
          autocomplete="off"
          spellcheck="false"
        />
        <span v-if="loading" class="spinner" />
        <button class="icon-btn" :title="zhCN.app.close" @click="closeSearch">✕</button>
      </header>

      <div class="results">
        <p v-if="!hasQuery" class="state hint">{{ zhCN.browser.emptyHint }}</p>
        <p v-else-if="loading && results.length === 0" class="state">{{ zhCN.picker.searching }}</p>
        <p v-else-if="error" class="state error">{{ error }}</p>
        <p v-else-if="isEmpty" class="state">{{ zhCN.app.searchEmpty }}</p>

        <template v-else>
          <p v-if="tags.length > 0" class="group-title">{{ zhCN.detail.tags }}</p>
          <div v-if="tags.length > 0" class="tag-row">
            <button v-for="tag in tags.slice(0, 12)" :key="tag.id" class="chip tag" @click="applyTag(tag)">
              {{ tag.name }}
            </button>
          </div>

          <p class="group-title">{{ zhCN.app.searchResults }}</p>
          <ul class="list">
            <li v-for="(asset, index) in results" :key="asset.id">
              <button
                class="row"
                :class="{ active: index === cursor }"
                @click="open(asset)"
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
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: var(--z-modal);
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 10vh var(--sp-6) var(--sp-8);
  background: var(--bg-overlay);
}

.palette {
  width: min(620px, 100%);
  max-height: 70vh;
  display: flex;
  flex-direction: column;
  background: var(--bg-panel);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-lg);
  box-shadow: var(--shadow-lg);
  overflow: hidden;
}

.search-head {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  padding: 0 var(--sp-3) 0 var(--sp-5);
  height: 44px;
  flex: none;
  border-bottom: 1px solid var(--border-subtle);
}

.glyph {
  font-size: var(--fs-xl);
  color: var(--fg-faint);
}

.search-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: none;
  background: none;
  padding: 0;
  font-size: var(--fs-lg);
}

.search-input:focus {
  box-shadow: none;
  border: none;
}

.results {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: var(--sp-3);
}

.state {
  padding: var(--sp-5);
  font-size: var(--fs-md);
  color: var(--fg-muted);
}

.state.error {
  color: var(--danger);
}

.group-title {
  padding: var(--sp-2) var(--sp-3);
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.tag-row {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
  padding: 0 var(--sp-3) var(--sp-3);
}

.tag {
  cursor: pointer;
}

.tag:hover {
  background: var(--accent-soft);
  color: var(--accent);
}

.list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  width: 100%;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  text-align: left;
}

.row.active {
  background: var(--bg-selected);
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
  gap: 1px;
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
</style>
