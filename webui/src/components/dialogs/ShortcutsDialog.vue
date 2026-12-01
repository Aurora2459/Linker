<script setup lang="ts">
/** Keyboard shortcut reference. Key names come from `keyboard` in the locale. */

import { closeDialog } from '../dialogState'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const rows: Array<{ keys: string; label: string }> = [
  { keys: '↑ / ↓', label: zhCN.keyboard.navigate },
  { keys: 'Enter', label: zhCN.keyboard.openItem },
  { keys: 'F2', label: zhCN.keyboard.renameItem },
  { keys: 'Delete', label: zhCN.keyboard.deleteItem },
  { keys: 'Ctrl / Cmd + X', label: zhCN.keyboard.cutItem },
  { keys: 'Ctrl / Cmd + C', label: zhCN.keyboard.copyItem },
  { keys: 'Ctrl / Cmd + V', label: zhCN.keyboard.pasteItem },
  { keys: 'Ctrl / Cmd + S', label: zhCN.keyboard.saveFile },
  { keys: 'Esc', label: zhCN.keyboard.closeDialog },
  { keys: 'Ctrl / Cmd + W', label: zhCN.keyboard.closeTab },
  { keys: 'Ctrl / Cmd + K', label: zhCN.keyboard.focusSearch },
  { keys: 'Ctrl / Cmd + B', label: zhCN.keyboard.toggleTree },
  { keys: 'Ctrl / Cmd + I', label: zhCN.keyboard.toggleDetail },
  { keys: 'Ctrl / Cmd + /', label: zhCN.keyboard.help },
  { keys: 'Backspace', label: zhCN.tree.root },
  { keys: 'F5', label: zhCN.app.refresh },
]
</script>

<template>
  <DialogShell :title="zhCN.keyboard.helpTitle" :width="440" @close="closeDialog()">
    <ul class="rows">
      <li v-for="row in rows" :key="row.keys" class="row">
        <kbd class="keys mono">{{ row.keys }}</kbd>
        <span class="label">{{ row.label }}</span>
      </li>
    </ul>

    <template #footer>
      <button class="btn is-primary" @click="closeDialog()">{{ zhCN.app.close }}</button>
    </template>
  </DialogShell>
</template>

<style scoped>
.rows {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.row {
  display: grid;
  grid-template-columns: 150px minmax(0, 1fr);
  gap: var(--sp-3);
  align-items: center;
  padding: var(--sp-2) var(--sp-1);
}

.keys {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  padding: 2px var(--sp-2);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-sm);
  background: var(--bg-panel-2);
  font-size: var(--fs-xs);
  color: var(--fg);
  white-space: nowrap;
}

.label {
  font-size: var(--fs-md);
  color: var(--fg-muted);
}
</style>
