<script setup lang="ts">
/**
 * Settings: theme, project root, read-only state, rescan, integrity, close.
 *
 * Nothing here is a hidden destructive action: closing the project and cleaning
 * temporary leftovers both go through their own confirmation dialogs.
 */

import { ref } from 'vue'
import { useProject, rescan } from '@/stores/project'
import { openDialog, closeDialog } from '../dialogState'
import { cycleTheme, resolvedTheme, themeChoice, setTheme } from '@/stores/theme'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const { project, readOnly } = useProject()

const busy = ref(false)

async function doRescan(): Promise<void> {
  busy.value = true
  try {
    await rescan()
  } finally {
    busy.value = false
  }
}

const themes: Array<{ id: 'system' | 'light' | 'dark'; label: string }> = [
  { id: 'system', label: zhCN.app.themeSystem },
  { id: 'light', label: zhCN.app.themeLight },
  { id: 'dark', label: zhCN.app.themeDark },
]

void cycleTheme
void resolvedTheme
</script>

<template>
  <DialogShell :title="zhCN.dialog.settingsTitle" :width="520" @close="closeDialog()">
    <section class="block">
      <h3 class="section-title">{{ zhCN.dialog.settingsTheme }}</h3>
      <div class="segmented">
        <button
          v-for="theme in themes"
          :key="theme.id"
          class="seg"
          :class="{ active: themeChoice === theme.id }"
          @click="setTheme(theme.id)"
        >
          {{ theme.label }}
        </button>
      </div>
    </section>

    <section class="block">
      <h3 class="section-title">{{ zhCN.dialog.settingsProjectRoot }}</h3>
      <p class="value mono truncate" :title="project?.root ?? ''">{{ project?.root ?? zhCN.app.none }}</p>
      <p v-if="readOnly" class="warn">
        <span class="badge tone-warn">{{ zhCN.dialog.settingsReadOnly }}</span>
        <span class="hint">{{ zhCN.dialog.settingsReadOnlyHint }}</span>
      </p>
    </section>

    <section class="block">
      <h3 class="section-title">{{ zhCN.dialog.settingsRescan }}</h3>
      <p class="hint">{{ zhCN.dialog.settingsRescanHint }}</p>
      <button class="btn is-sm" :disabled="busy" @click="doRescan">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.settingsRescan }}
      </button>
    </section>

    <section class="block">
      <h3 class="section-title">{{ zhCN.dialog.settingsIntegrity }}</h3>
      <button class="btn is-sm" @click="openDialog('integrity', { report: null })">
        {{ zhCN.dialog.settingsIntegrity }}
      </button>
    </section>

    <section class="block">
      <h3 class="section-title">{{ zhCN.dialog.settingsCloseProject }}</h3>
      <button class="btn is-sm is-danger" @click="openDialog('close-project', null)">
        {{ zhCN.dialog.settingsCloseProject }}
      </button>
    </section>

    <template #footer>
      <button class="btn is-primary" @click="closeDialog()">{{ zhCN.app.done }}</button>
    </template>
  </DialogShell>
</template>

<style scoped>
.block {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding-bottom: var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
}

.block:last-of-type {
  border-bottom: none;
  padding-bottom: 0;
}

.section-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.value {
  font-size: var(--fs-sm);
  color: var(--fg);
}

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
  padding: var(--sp-2);
  border-radius: var(--r-sm);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.seg.active {
  background: var(--bg-raised);
  color: var(--fg-strong);
  box-shadow: var(--shadow-sm);
}

.warn {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  align-items: flex-start;
}
</style>
