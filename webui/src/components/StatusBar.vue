<script setup lang="ts">
/** Bottom status strip: item counts, selection, project state, server version. */

import { computed } from 'vue'
import { useBrowser } from '@/stores/browser'
import { useProject } from '@/stores/project'
import { useTabs } from '@/stores/tabs'
import zhCN from '@/locales/zh-CN'

const { sortedEntries, currentDir, selectedPaths, loading } = useBrowser()
const { project, serverVersion, readOnly } = useProject()
const { dirtyTabs } = useTabs()

const itemText = computed(() => zhCN.browser.itemCount.replace('{n}', String(sortedEntries.value.length)))
const selectedText = computed(() =>
  zhCN.browser.selectedCount.replace('{n}', String(selectedPaths.value.length)),
)
const projectState = computed(() => {
  if (!project.value) return zhCN.app.none
  if (readOnly.value) return zhCN.detail.readOnly
  return zhCN.status.present
})
</script>

<template>
  <footer class="statusbar">
    <span class="item">{{ itemText }}</span>
    <span v-if="selectedPaths.length > 0" class="item selected">{{ selectedText }}</span>
    <span v-if="loading" class="item">
      <span class="spinner tiny" />
      {{ zhCN.browser.loading }}
    </span>

    <span class="dir truncate mono" :title="currentDir">{{ currentDir || zhCN.tree.root }}</span>

    <span class="grow" />

    <span v-if="dirtyTabs.length > 0" class="item dirty">
      {{ zhCN.tabs.dirty }} · {{ dirtyTabs.length }}
    </span>
    <span v-if="project" class="item" :title="project.root">
      {{ zhCN.detail.status }}：{{ projectState }}
    </span>
    <span v-if="project" class="item mono">
      {{ zhCN.browser.name }} {{ project.assetCount }}
      <template v-if="project.missingCount > 0">
        / {{ zhCN.status.missing }} {{ project.missingCount }}
      </template>
    </span>
    <span v-if="serverVersion" class="item muted mono">v{{ serverVersion }}</span>
  </footer>
</template>

<style scoped>
.statusbar {
  display: flex;
  align-items: center;
  gap: var(--sp-4);
  height: 24px;
  flex: none;
  padding: 0 var(--sp-4);
  border-top: 1px solid var(--border);
  background: var(--bg-panel);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  overflow: hidden;
  white-space: nowrap;
}

.item {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  flex: none;
}

.selected {
  color: var(--accent);
}

.dirty {
  color: var(--warn);
}

.muted {
  color: var(--fg-faint);
}

.dir {
  flex: 0 1 auto;
  min-width: 0;
  max-width: 40%;
  color: var(--fg-faint);
  overflow: hidden;
  text-overflow: ellipsis;
}

.grow {
  flex: 1;
}

.tiny {
  width: 10px;
  height: 10px;
  border-width: 1.5px;
}
</style>
