<script setup lang="ts">
/**
 * Multi-tab strip. The first tab is the permanent browser tab; file tabs are
 * closable and show a dirty dot when the editor has unsaved changes.
 */

import { computed, ref } from 'vue'
import {
  activateBrowser,
  activateTab,
  closeAllTabs,
  closeCleanTabs,
  closeOtherTabs,
  closeTab,
  tabTitle,
  useTabs,
} from '@/stores/tabs'
import { openDialog } from './dialogState'
import zhCN from '@/locales/zh-CN'

const { BROWSER_TAB, activeId, dirtyTabs, tabs } = useTabs()

const menuFor = ref<string | null>(null)

function select(id: string): void {
  activateTab(id)
  menuFor.value = null
}

function selectBrowser(): void {
  activateBrowser()
  menuFor.value = null
}

function requestClose(id: string): void {
  const tab = tabs.value.find((item) => item.id === id)
  if (!tab) return
  if (tab.dirty) {
    openDialog('unsaved', { tabId: tab.id, name: tab.name })
    return
  }
  closeTab(id)
}

function closeOthers(id: string): void {
  const blocked = dirtyTabs.value.find((tab) => tab.id !== id)
  menuFor.value = null
  if (blocked) {
    // Never discard another tab's unsaved work behind a one-click menu item.
    openDialog('unsaved', { tabId: blocked.id, name: blocked.name })
    return
  }
  closeOtherTabs(id)
}

function closeAll(): void {
  const blocked = dirtyTabs.value[0]
  menuFor.value = null
  if (blocked) {
    openDialog('unsaved', { tabId: blocked.id, name: blocked.name })
    return
  }
  closeAllTabs()
}

function closeSaved(): void {
  menuFor.value = null
  closeCleanTabs()
}

const hasFileTabs = computed(() => tabs.value.length > 0)
const hasDirty = computed(() => dirtyTabs.value.length > 0)
</script>

<template>
  <div class="tabbar">
    <div class="tabs">
      <button
        class="tab browser-tab"
        :class="{ active: activeId === BROWSER_TAB }"
        @click="selectBrowser"
      >
        <span class="tab-glyph">▦</span>
        <span class="tab-label">{{ zhCN.tree.root }}</span>
      </button>

      <div
        v-for="tab in tabs"
        :key="tab.id"
        class="tab"
        :class="{ active: tab.id === activeId, dirty: tab.dirty }"
        role="tab"
        :aria-selected="tab.id === activeId"
        @click="select(tab.id)"
        @auxclick.middle.prevent="requestClose(tab.id)"
        @contextmenu.prevent="menuFor = menuFor === tab.id ? null : tab.id"
      >
        <span v-if="tab.readOnly" class="tab-lock" :title="zhCN.tabs.readonly">🔒</span>
        <span class="tab-label truncate" :title="tabTitle(tab)">{{ tab.name }}</span>
        <span v-if="tab.shownVersionName" class="tab-version truncate">{{ tab.shownVersionName }}</span>
        <span v-if="tab.dirty" class="dot" :title="zhCN.tabs.dirty" />
        <button class="tab-close" :title="zhCN.tabs.close" @click.stop="requestClose(tab.id)">✕</button>

        <div v-if="menuFor === tab.id" class="tab-menu" @click.stop>
          <button class="menu-item" @click="requestClose(tab.id)">{{ zhCN.tabs.close }}</button>
          <button class="menu-item" @click="closeOthers(tab.id)">{{ zhCN.tabs.closeOthers }}</button>
          <button class="menu-item" @click="closeSaved">{{ zhCN.tabs.closeSaved }}</button>
          <button class="menu-item" @click="closeAll">{{ zhCN.tabs.closeAll }}</button>
        </div>
      </div>

      <button v-if="hasDirty" class="tabbar-note" :title="zhCN.tabs.dirty">
        <span class="dot" />
        {{ zhCN.preview.editorDirty }}
      </button>
    </div>

    <div class="tabbar-actions">
      <button
        class="icon-btn"
        :title="zhCN.tabs.closeSaved"
        :disabled="!hasFileTabs"
        @click="closeSaved"
      >
        ⌫
      </button>
      <button class="icon-btn" :title="zhCN.tabs.closeAll" :disabled="!hasFileTabs" @click="closeAll">
        ✕
      </button>
    </div>
  </div>
</template>

<style scoped>
.tabbar {
  display: flex;
  align-items: stretch;
  height: var(--tabbar-h);
  flex: none;
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  padding-left: var(--sp-2);
}

.tabs {
  display: flex;
  align-items: flex-end;
  gap: 1px;
  flex: 1;
  min-width: 0;
  overflow-x: auto;
  overflow-y: hidden;
  scrollbar-width: thin;
}

.tabs::-webkit-scrollbar {
  height: 3px;
}

.tab {
  position: relative;
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  max-width: 220px;
  height: calc(var(--tabbar-h) - 6px);
  padding: 0 var(--sp-2) 0 var(--sp-4);
  border-radius: var(--r-sm) var(--r-sm) 0 0;
  border: 1px solid transparent;
  border-bottom: none;
  color: var(--fg-muted);
  font-size: var(--fs-md);
  flex: none;
}

.tab:hover {
  background: var(--bg-hover);
  color: var(--fg);
}

.tab.active {
  background: var(--bg-app);
  border-color: var(--border);
  color: var(--fg-strong);
}

.browser-tab {
  padding-right: var(--sp-4);
}

.tab-glyph {
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}

.tab-label {
  max-width: 140px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tab-version {
  max-width: 70px;
  font-size: var(--fs-xs);
  color: var(--accent);
}

.tab-lock {
  font-size: var(--fs-xs);
}

.dot {
  width: 6px;
  height: 6px;
  flex: none;
  border-radius: 50%;
  background: var(--warn);
}

.tab-close {
  width: 16px;
  height: 16px;
  border-radius: var(--r-sm);
  color: var(--fg-faint);
  font-size: var(--fs-xs);
  line-height: 1;
  flex: none;
  opacity: 0;
}

.tab:hover .tab-close,
.tab.active .tab-close {
  opacity: 1;
}

.tab-close:hover {
  background: var(--bg-active);
  color: var(--fg-strong);
}

.tab-menu {
  position: absolute;
  top: calc(100% + 2px);
  left: 0;
  z-index: var(--z-dropdown);
  min-width: 170px;
  padding: var(--sp-2);
  background: var(--bg-raised);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-md);
  box-shadow: var(--shadow-md);
  display: flex;
  flex-direction: column;
}

.menu-item {
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  text-align: left;
  font-size: var(--fs-md);
  color: var(--fg);
  white-space: nowrap;
}

.menu-item:hover {
  background: var(--bg-hover);
}

.tabbar-note {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  height: calc(var(--tabbar-h) - 6px);
  padding: 0 var(--sp-3);
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  flex: none;
}

.tabbar-actions {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  padding: 0 var(--sp-2);
  flex: none;
}
</style>
