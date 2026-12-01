<script setup lang="ts">
/**
 * Ready-state skeleton: top bar, tree / centre / detail columns, status bar,
 * plus the global keyboard layer (Esc closes the topmost surface, list keys
 * drive the browser, Ctrl/Cmd+K focuses search).
 */

import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import FileTree from './FileTree.vue'
import TabBar from './TabBar.vue'
import BrowserPane from './BrowserPane.vue'
import PreviewSurface from './PreviewSurface.vue'
import DetailPanel from './DetailPanel.vue'
import StatusBar from './StatusBar.vue'
import ModalHost from './ModalHost.vue'
import ContextMenu from './ContextMenu.vue'
import SearchPalette from './SearchPalette.vue'
import ConnectionNotice from './ConnectionNotice.vue'
import GraphView from './GraphView.vue'
import { activateEntry, focusAsset, refreshDirectory } from './actions'
import * as api from '@/api/client'
import { openDialog } from './dialogState'
import { useProject } from '@/stores/project'
import {
  closeContextMenu,
  closeModal,
  closeSearch,
  setLeftWidth,
  setRightWidth,
  toggleLeft,
  toggleRight,
  useUi,
} from '@/stores/ui'
import { useTabs } from '@/stores/tabs'
import {
  entryByPath,
  goUp,
  loadDirectory,
  moveFocus,
  setSelection,
  useBrowser,
} from '@/stores/browser'
import { cycleTheme, resolvedTheme, themeChoice } from '@/stores/theme'
import { loadTags } from '@/stores/tags'
import { reportError, toastInfo, toastOk, toastWarn } from '@/stores/toast'
import { startConnectionWatch, stopConnectionWatch } from '@/stores/connection'
import zhCN from '@/locales/zh-CN'
import { dirname } from '@/utils/path'
import type { Entry } from '@/api/types'

const { project, readOnly } = useProject()
const { contextMenu, leftVisible, leftWidth, rightVisible, rightWidth, modal, searchOpen } = useUi()
const { activeId, isBrowserActive, tabs } = useTabs()
const {
  focusedEntry,
  selectedPaths,
  currentDir,
} = useBrowser()

/**
 * File clipboard — cut only.
 *
 * Holds project-relative paths, never bytes: a cut is not applied until paste,
 * and paste delegates to `/api/fs/move` so the cross-volume copy→verify→delete
 * sequence and the same-name 409 rule stay enforced in exactly one place.
 *
 * Copy goes through `/api/fs/copy`: the server copies bytes and registers the
 * duplicate as a NEW identity, so a copied file never inherits the original's
 * history, tags or relations (identity rules forbid merging by content).
 */
type ClipMode = 'cut' | 'copy'
const clipboard = ref<{ mode: ClipMode; paths: string[] } | null>(null)

/** Paths the clipboard should act on: the selection, or the focused row. */
function clipTargets(): string[] {
  if (selectedPaths.value.length > 0) return [...selectedPaths.value]
  const entry = focusedEntry.value
  return entry ? [entry.relPath] : []
}

function cutSelection(): void {
  const paths = clipTargets()
  if (paths.length === 0) return
  clipboard.value = { mode: 'cut', paths }
  toastInfo(zhCN.toast.cutReady.replace('{n}', String(paths.length)))
}

function copySelection(): void {
  const paths = clipTargets()
  if (paths.length === 0) return
  clipboard.value = { mode: 'copy', paths }
  toastInfo(zhCN.toast.copyReady.replace('{n}', String(paths.length)))
}

async function pasteInto(destDir: string): Promise<void> {
  const clip = clipboard.value
  if (!clip || clip.paths.length === 0) return

  // Pasting a folder into itself (or into its own subtree) would recurse.
  const invalid = clip.paths.filter(
    (path) => destDir === path || destDir.startsWith(`${path}/`),
  )
  if (invalid.length > 0) {
    toastWarn(zhCN.toast.pasteIntoSelf)
    return
  }

  const isCut = clip.mode === 'cut'
  let done = 0
  for (const path of clip.paths) {
    try {
      if (isCut) await api.movePath(path, destDir)
      else await api.copyPath(path, destDir)
      done += 1
    } catch (cause) {
      // A 409 on one item must not abort the rest, and must never be silent.
      reportError(cause)
      break
    }
  }

  if (done > 0) {
    const template = isCut ? zhCN.toast.moved : zhCN.toast.copied
    toastOk(template.replace('{n}', String(done)))
    await refreshDirectory()
    // Keep the clipboard when only part of the batch landed, so the user can
    // retry the remainder after resolving the conflict.
    if (done === clip.paths.length) clipboard.value = null
  }
}

/** 关系图是否占据中间区域；打开时不显示标签页内容。 */
const graphOpen = ref(false)

const dragging = ref<'left' | 'right' | null>(null)

const leftStyle = computed(() => ({ width: `${leftWidth.value}px` }))
const rightStyle = computed(() => ({ width: `${rightWidth.value}px` }))

const themeLabel = computed(() => {
  switch (themeChoice.value) {
    case 'light':
      return zhCN.app.themeLight
    case 'dark':
      return zhCN.app.themeDark
    default:
      return zhCN.app.themeSystem
  }
})

const themeGlyph = computed(() => (resolvedTheme.value === 'light' ? '☀' : '☾'))

function handleActivate(entry: Entry): void {
  activateEntry(entry)
}

function openSearchPalette(): void {
  searchOpen.value = true
}

async function beginDrag(side: 'left' | 'right', event: MouseEvent): Promise<void> {
  event.preventDefault()
  dragging.value = side
  const startX = event.clientX
  const startWidth = side === 'left' ? leftWidth.value : rightWidth.value
  const sign = side === 'left' ? 1 : -1

  function move(moveEvent: MouseEvent): void {
    const next = startWidth + (moveEvent.clientX - startX) * sign
    if (side === 'left') setLeftWidth(next)
    else setRightWidth(next)
  }

  function up(): void {
    dragging.value = null
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', up)
  }

  window.addEventListener('mousemove', move)
  window.addEventListener('mouseup', up)
}

/**
 * Global keys. A dialog or the palette handles Esc itself (they capture the
 * event first), so this layer only sees what is left over.
 */
function onKeydown(event: KeyboardEvent): void {
  const target = event.target as HTMLElement | null
  const inField =
    !!target &&
    (target.tagName === 'INPUT' ||
      target.tagName === 'TEXTAREA' ||
      target.tagName === 'SELECT' ||
      target.isContentEditable)
  const mod = event.ctrlKey || event.metaKey

  if (event.key === 'Escape') {
    if (contextMenu.value) closeContextMenu()
    else if (searchOpen.value) closeSearch()
    return
  }

  if (mod && event.key.toLowerCase() === 'k') {
    event.preventDefault()
    searchOpen.value = true
    return
  }
  if (mod && event.key.toLowerCase() === 'b') {
    event.preventDefault()
    toggleLeft()
    return
  }
  if (mod && event.key.toLowerCase() === 'i') {
    event.preventDefault()
    toggleRight()
    return
  }
  if (mod && event.key === '/') {
    event.preventDefault()
    openDialog('shortcuts', null)
    return
  }
  if (mod && event.key.toLowerCase() === 's') {
    if (inField) return
    event.preventDefault()
    window.dispatchEvent(new CustomEvent('linker:save-active'))
    return
  }

  if (inField || modal.value !== 'none' || searchOpen.value) return

  // ---- clipboard: cut / paste (copy needs a backend endpoint that does not
  // exist yet — see the clipboard comment below) ----
  if (mod && event.key.toLowerCase() === 'x') {
    event.preventDefault()
    cutSelection()
    return
  }
  if (mod && event.key.toLowerCase() === 'c') {
    event.preventDefault()
    copySelection()
    return
  }
  if (mod && event.key.toLowerCase() === 'v') {
    event.preventDefault()
    void pasteInto(currentDir.value)
    return
  }

  if (event.key === 'Delete') {
    const entry = focusedEntry.value
    if (!entry) return
    event.preventDefault()
    openDialog('delete', { paths: [entry.relPath], names: [entry.name] })
    return
  }
  if (event.key === 'F2') {
    const entry = focusedEntry.value
    if (!entry) return
    event.preventDefault()
    openDialog('rename', { path: entry.relPath, name: entry.name, assetId: entry.assetId })
    return
  }
  if (event.key === 'Enter') {
    const entry = focusedEntry.value
    if (!entry) return
    event.preventDefault()
    activateEntry(entry)
    return
  }
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    moveFocus(1)
    return
  }
  if (event.key === 'ArrowUp') {
    event.preventDefault()
    moveFocus(-1)
    return
  }
  if (event.key === 'Backspace') {
    event.preventDefault()
    void goUp()
    return
  }
  if (event.key === 'F5') {
    event.preventDefault()
    window.dispatchEvent(new CustomEvent('linker:refresh-dir'))
  }
}


watch(activeId, () => closeContextMenu())

/**
 * Cross-component navigation bus.
 *
 * The preview surface and the relation panel do not own the tab list or the
 * browser store, so they announce a jump and this shell — which holds both —
 * performs it. Without these listeners a click on a relation target or a
 * relative Markdown link does nothing at all.
 */
async function onOpenAsset(event: Event): Promise<void> {
  const detail = (event as CustomEvent<{ assetId?: string; relPath?: string; name?: string }>).detail
  if (!detail?.assetId) return
  closeModal()
  // Jumping from a relation must actually land somewhere: switching the right
  // panel alone looked like nothing happened. Navigate the browser to the
  // target's folder, select it, and open its tab so the file is what the user
  // is now looking at.
  const entry = detail.relPath ? entryByPath(detail.relPath) : null
  if (entry) {
    const dir = dirname(entry.relPath)
    if (dir !== currentDir.value) await loadDirectory(dir)
    setSelection([entry.relPath])
    activateEntry(entry)
    return
  }
  // Not in the current listing: resolve by path, then fall back to the detail.
  if (detail.relPath) {
    const dir = dirname(detail.relPath)
    await loadDirectory(dir)
    const again = entryByPath(detail.relPath)
    if (again) {
      setSelection([again.relPath])
      activateEntry(again)
      return
    }
  }
  focusAsset(detail.assetId)
}

function onOpenPath(event: Event): void {
  const detail = (event as CustomEvent<{ relPath?: string }>).detail
  const relPath = detail?.relPath
  if (!relPath) return
  // A relative link only carries a path, so resolve it against the live
  // listing before falling back to a plain directory jump.
  const known = entryByPath(relPath)
  if (known) {
    activateEntry(known)
    closeModal()
    return
  }
  const parent = dirname(relPath)
  void loadDirectory(parent).then(() => {
    const again = entryByPath(relPath)
    if (again) activateEntry(again)
    else toastWarn(zhCN.error.linkTargetMissing)
  })
  closeModal()
}

function onRefreshDir(): void {
  refreshDirectory()
}

/** Context-menu entry point for cut/copy, sharing the one clipboard. */
function onClip(event: Event): void {
  const detail = (event as CustomEvent<{ op: string; paths: string[] }>).detail
  if (!detail || detail.paths.length === 0) return
  const op = detail.op === 'copy' ? 'copy' : 'cut'
  clipboard.value = { mode: op, paths: detail.paths }
  const template = op === 'copy' ? zhCN.toast.copyReady : zhCN.toast.cutReady
  toastInfo(template.replace('{n}', String(detail.paths.length)))
}

function onPaste(event: Event): void {
  const detail = (event as CustomEvent<{ dir?: string }>).detail
  void pasteInto(detail?.dir ?? currentDir.value)
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('linker:open-asset', onOpenAsset)
  window.addEventListener('linker:open-path', onOpenPath)
  window.addEventListener('linker:refresh-dir', onRefreshDir)
  window.addEventListener('linker:clip', onClip)
  window.addEventListener('linker:paste', onPaste)
  startConnectionWatch()
  void loadTags()
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('linker:open-asset', onOpenAsset)
  window.removeEventListener('linker:open-path', onOpenPath)
  window.removeEventListener('linker:refresh-dir', onRefreshDir)
  window.removeEventListener('linker:clip', onClip)
  window.removeEventListener('linker:paste', onPaste)
  stopConnectionWatch()
})
</script>

<template>
  <div class="shell" :class="{ dragging }">
    <header class="topbar">
      <button
        class="icon-btn"
        :title="leftVisible ? zhCN.tree.collapse : zhCN.tree.show"
        @click="toggleLeft"
      >
        {{ leftVisible ? '‹' : '›' }}
      </button>

      <div class="brand">
        <span class="brand-name">{{ zhCN.app.name }}</span>
        <span class="brand-sep">·</span>
        <span class="project-name truncate" :title="project?.root ?? ''">
          {{ project?.name ?? '' }}
        </span>
        <span v-if="readOnly" class="badge tone-warn">{{ zhCN.detail.readOnly }}</span>
      </div>

      <div class="grow" />

      <button class="search-trigger" :title="zhCN.app.search" @click="openSearchPalette">
        <span class="search-glyph">⌕</span>
        <span class="search-text">{{ zhCN.app.searchPlaceholder }}</span>
        <span class="search-kbd mono">Ctrl K</span>
      </button>

      <button class="icon-btn" :title="`${zhCN.app.theme}：${themeLabel}`" @click="cycleTheme">
        {{ themeGlyph }}
      </button>
      <button
        class="icon-btn"
        :class="{ 'is-active': graphOpen }"
        :title="zhCN.graph.open"
        @click="graphOpen = !graphOpen"
      >
        ⬡
      </button>
      <button class="icon-btn" :title="zhCN.app.settings" @click="openDialog('settings', null)">
        ⚙
      </button>
      <button
        class="icon-btn"
        :title="rightVisible ? zhCN.detail.collapse : zhCN.detail.expand"
        @click="toggleRight"
      >
        {{ rightVisible ? '›' : '‹' }}
      </button>
    </header>

    <div class="columns">
      <aside v-show="leftVisible" class="col-left" :style="leftStyle">
        <FileTree @activate="handleActivate" />
      </aside>
      <div
        v-show="leftVisible"
        class="resizer"
        :title="zhCN.tree.resize"
        @mousedown="beginDrag('left', $event)"
      />

      <main class="col-center">
        <TabBar @activate="handleActivate" />
        <div class="center-body">
          <GraphView v-if="graphOpen" />
          <template v-else>
            <BrowserPane v-show="isBrowserActive" @activate="handleActivate" />
            <PreviewSurface
              v-for="tab in tabs"
              v-show="tab.id === activeId"
              :key="tab.id"
              :tab="tab"
            />
          </template>
        </div>
      </main>

      <div
        v-show="rightVisible"
        class="resizer"
        :title="zhCN.detail.resize"
        @mousedown="beginDrag('right', $event)"
      />
      <aside v-show="rightVisible" class="col-right" :style="rightStyle">
        <DetailPanel />
      </aside>
    </div>

    <StatusBar />

    <ConnectionNotice />

    <ContextMenu />
    <SearchPalette />
    <ModalHost />
  </div>
</template>

<style scoped>
.shell {
  display: flex;
  flex-direction: column;
  height: 100%;
  overflow: hidden;
  background: var(--bg-app);
}

.dragging {
  user-select: none;
  cursor: col-resize;
}

.topbar {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  height: var(--topbar-h);
  flex: none;
  padding: 0 var(--sp-4);
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}

.brand {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  min-width: 0;
  font-size: var(--fs-md);
}

.brand-name {
  font-weight: 700;
  letter-spacing: 0.02em;
  color: var(--fg-strong);
}

.brand-sep {
  color: var(--fg-faint);
}

.project-name {
  max-width: 260px;
  color: var(--fg);
}

.grow {
  flex: 1;
}

.search-trigger {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  width: min(320px, 34vw);
  height: 26px;
  padding: 0 var(--sp-3) 0 var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--r-pill);
  background: var(--bg-input);
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  text-align: left;
}

.search-trigger:hover {
  border-color: var(--border-strong);
  color: var(--fg-muted);
}

.search-glyph {
  font-size: var(--fs-lg);
  line-height: 1;
}

.search-text {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.search-kbd {
  font-size: var(--fs-xs);
  opacity: 0.7;
}

.columns {
  flex: 1;
  display: flex;
  min-height: 0;
}

.col-left,
.col-right {
  flex: none;
  min-width: 0;
  background: var(--bg-panel);
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

.col-left {
  border-right: 1px solid var(--border);
}

.col-right {
  border-left: 1px solid var(--border);
}

.resizer {
  flex: none;
  width: var(--resizer-w);
  margin: 0 -2px;
  cursor: col-resize;
  z-index: 1;
  background: transparent;
}

.resizer:hover {
  background: var(--accent-soft);
}

.col-center {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-app);
}

.center-body {
  flex: 1;
  min-height: 0;
  position: relative;
  display: flex;
}
</style>
