<script setup lang="ts">
/**
 * Context menu. The target entry (or empty space) comes from `stores/ui`, so
 * Esc has exactly one place to close and the menu knows which row it acts on.
 */

import { computed } from 'vue'
import type { Entry } from '@/api/types'
import { closeContextMenu, useUi } from '@/stores/ui'
import { useBrowser } from '@/stores/browser'
import { openTab } from '@/stores/tabs'
import { openDialog } from './dialogState'
import { activateEntry } from './actions'
import { reportError, toastOk } from '@/stores/toast'
import * as api from '@/api/client'
import zhCN from '@/locales/zh-CN'

const { contextMenu } = useUi()
const { selectedEntries, currentDir, refresh } = useBrowser()

interface MenuItem {
  label: string
  action: () => void
  danger?: boolean
  disabled?: boolean
  dividerBefore?: boolean
}

const entry = computed<Entry | null>(() => contextMenu.value?.target.entry ?? null)
const dir = computed(() => contextMenu.value?.target.dir ?? currentDir.value)

/** Clicked row when it is part of the selection, otherwise the whole selection. */
const targets = computed<Entry[]>(() => {
  const clicked = entry.value
  if (!clicked) return selectedEntries.value
  const selected = selectedEntries.value
  if (selected.some((item) => item.relPath === clicked.relPath)) return selected
  return [clicked]
})

const fileTargets = computed(() => targets.value.filter((item) => !item.isDir))
void fileTargets

async function copyPath(): Promise<void> {
  const path = entry.value?.relPath ?? currentDir.value
  try {
    await navigator.clipboard.writeText(path)
    toastOk(zhCN.toast.saved)
  } catch (cause) {
    reportError(cause, zhCN.toast.clipboardFailed)
  }
}

async function openExternal(): Promise<void> {
  const target = entry.value
  if (!target) return
  try {
    if (target.assetId) await api.openExternal({ assetId: target.assetId })
    else await api.openExternal({ path: target.relPath })
  } catch (cause) {
    reportError(cause, zhCN.toast.openExternalFailed)
  }
}

async function reveal(): Promise<void> {
  const target = entry.value
  if (!target) return
  try {
    if (target.assetId) await api.revealInFolder({ assetId: target.assetId })
    else await api.revealInFolder({ path: target.relPath })
  } catch (cause) {
    reportError(cause)
  }
}

async function rescan(): Promise<void> {
  try {
    await api.rescanProject()
    toastOk(zhCN.toast.rescanDone)
    await refresh()
  } catch (cause) {
    reportError(cause)
  }
}

function openInNewTab(): void {
  const target = entry.value
  if (!target?.assetId) return
  openTab({
    assetId: target.assetId,
    relPath: target.relPath,
    name: target.name,
    kind: target.kind,
  })
}

const items = computed<MenuItem[]>(() => {
  const target = entry.value
  const list: MenuItem[] = []

  if (!target) {
    list.push(
      { label: zhCN.menu.newFolder, action: () => openDialog('new-folder', { dir: dir.value }) },
      { label: zhCN.menu.refreshDir, action: () => void refresh() },
      { label: zhCN.menu.rescan, action: () => void rescan() },
    )
    return list
  }

  if (target.isDir) {
    list.push(
      { label: zhCN.menu.open, action: () => activateEntry(target) },
      { label: zhCN.menu.rename, action: () => openDialog('rename', { path: target.relPath, name: target.name, assetId: target.assetId }) },
      { label: zhCN.menu.moveTo, action: () => openDialog('move', { paths: [target.relPath], fromDir: dir.value }) },
      {
        label: zhCN.menu.cut,
        action: () =>
          window.dispatchEvent(
            new CustomEvent('linker:clip', { detail: { op: 'cut', paths: targets.value.map((i) => i.relPath) } }),
          ),
      },
      {
        label: zhCN.menu.copy,
        action: () =>
          window.dispatchEvent(
            new CustomEvent('linker:clip', { detail: { op: 'copy', paths: targets.value.map((i) => i.relPath) } }),
          ),
      },
      { label: zhCN.menu.reveal, action: () => void reveal() },
      { label: zhCN.menu.copyPath, action: () => void copyPath(), dividerBefore: true },
      {
        label: zhCN.menu.delete,
        danger: true,
        action: () => openDialog('delete', { paths: targets.value.map((item) => item.relPath), names: targets.value.map((item) => item.name) }),
      },
    )
    return list
  }

  list.push(
    { label: zhCN.menu.open, action: () => activateEntry(target) },
    { label: zhCN.menu.openInNewTab, action: openInNewTab, disabled: !target.assetId },
    { label: zhCN.menu.openExternal, action: () => void openExternal() },
    { label: zhCN.menu.reveal, action: () => void reveal() },
  )

  // Filling a template needs an asset id (the dialog reads through the session
  // API). The menu is built synchronously, so whether the document actually
  // opts in is checked when the dialog opens, not here.
  if (target.kind === 'markdown' && target.assetId) {
    list.push({
      label: zhCN.menu.fillTemplate,
      dividerBefore: true,
      action: () =>
        openDialog('template-fill', {
          assetId: target.assetId as string,
          relPath: target.relPath,
          name: target.name,
        }),
    })
  }

  if (target.assetId) {
    list.push({
      label: zhCN.menu.saveVersion,
      action: () => openDialog('save-version', { assetId: target.assetId as string, suggestName: '' }),
      dividerBefore: true,
    })
    if (!target.versioned) {
      list.push({
        label: zhCN.menu.enableVersioning,
        action: async () => {
          try {
            await api.enableVersioning(target.assetId as string)
            await refresh()
          } catch (cause) {
            reportError(cause)
          }
        },
      })
    }
  }

  list.push(
    { label: zhCN.menu.rename, action: () => openDialog('rename', { path: target.relPath, name: target.name, assetId: target.assetId }), dividerBefore: true },
    { label: zhCN.menu.moveTo, action: () => openDialog('move', { paths: targets.value.map((item) => item.relPath), fromDir: dir.value }) },
    { label: zhCN.menu.copyPath, action: () => void copyPath() },
    {
      label: zhCN.menu.delete,
      danger: true,
      dividerBefore: true,
      action: () =>
        openDialog('delete', {
          paths: targets.value.map((item) => item.relPath),
          names: targets.value.map((item) => item.name),
        }),
    },
  )
  return list
})

const position = computed(() => {
  const menu = contextMenu.value
  if (!menu) return { left: '0px', top: '0px' }
  // Keep the menu inside the viewport.
  const width = 200
  const height = Math.min(items.value.length * 30 + 16, 420)
  const left = Math.min(menu.x, window.innerWidth - width - 8)
  const top = Math.min(menu.y, window.innerHeight - height - 8)
  return { left: `${Math.max(8, left)}px`, top: `${Math.max(8, top)}px` }
})

function run(item: MenuItem): void {
  if (item.disabled) return
  closeContextMenu()
  item.action()
}
</script>

<template>
  <div
    v-if="contextMenu"
    class="backdrop"
    @mousedown="closeContextMenu"
    @contextmenu.prevent="closeContextMenu"
  >
    <div class="menu" :style="position" @mousedown.stop>
      <template v-for="(item, index) in items" :key="`${item.label}-${index}`">
        <div v-if="item.dividerBefore" class="divider" />
        <button
          class="item"
          :class="{ danger: item.danger, disabled: item.disabled }"
          :disabled="item.disabled"
          @click="run(item)"
        >
          {{ item.label }}
        </button>
      </template>
    </div>
  </div>
</template>

<style scoped>
.backdrop {
  position: fixed;
  inset: 0;
  z-index: var(--z-context);
}

.menu {
  position: fixed;
  min-width: 190px;
  padding: var(--sp-2);
  background: var(--bg-raised);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-md);
  box-shadow: var(--shadow-lg);
  display: flex;
  flex-direction: column;
}

.item {
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  text-align: left;
  font-size: var(--fs-md);
  color: var(--fg);
  white-space: nowrap;
}

.item:hover:not(:disabled) {
  background: var(--bg-hover);
}

.item.danger {
  color: var(--danger);
}

.item.danger:hover:not(:disabled) {
  background: var(--danger-soft);
}

.item.disabled {
  opacity: 0.4;
  cursor: default;
}

.divider {
  height: 1px;
  background: var(--border-subtle);
  margin: var(--sp-1) 0;
}
</style>
