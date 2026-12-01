<script setup lang="ts">
/**
 * Restore a historical version into the working file.
 *
 * This is the only place that writes historical bytes back to disk, so it is a
 * separate dialog from viewing (docs/BEHAVIOR.md §2). When the working file has
 * unsaved changes the API requires an explicit `onDirty` choice, and all three
 * of its values map to a real button here — there is no default.
 */

import { ref } from 'vue'
import * as api from '@/api/client'
import { reloadCurrent } from '@/stores/asset'
import { refresh } from '@/stores/browser'
import { reportError, toastOk } from '@/stores/toast'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  assetId: string
  versionId: string
  versionName: string
  /** Working file differs from its baseline: the user must decide. */
  dirty: boolean
}>()

const emit = defineEmits<{ close: []; done: [] }>()

const busy = ref(false)
const errorText = ref<string | null>(null)

/** save-current keeps the edits as a version; overwrite discards them. */
async function submit(onDirty: 'save-current' | 'overwrite'): Promise<void> {
  busy.value = true
  errorText.value = null
  try {
    await api.restoreVersion(props.versionId, { onDirty })
    toastOk(zhCN.dialog.restoreSuccess)
    await reloadCurrent()
    await refresh()
    emit('done')
    emit('close')
  } catch (cause) {
    errorText.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <DialogShell
    :title="dirty ? zhCN.dialog.restoreDirtyTitle : zhCN.dialog.restoreTitle"
    :subtitle="dirty ? zhCN.dialog.restoreDirtyBody : zhCN.dialog.restoreBody.replace('{name}', versionName)"
    tone="danger"
    :width="500"
    @close="emit('close')"
  >
    <p v-if="errorText" class="error">{{ errorText }}</p>

    <div v-if="dirty" class="choices">
      <button class="choice" :disabled="busy" @click="submit('save-current')">
        <strong class="choice-title">{{ zhCN.dialog.restoreSaveCurrent }}</strong>
        <span class="choice-hint">{{ zhCN.status.modifiedHint }}</span>
      </button>
      <button class="choice danger" :disabled="busy" @click="submit('overwrite')">
        <strong class="choice-title">{{ zhCN.dialog.restoreOverwrite }}</strong>
        <span class="choice-hint">{{ zhCN.dialog.deletePermanentWarning }}</span>
      </button>
    </div>

    <p v-else class="hint">{{ zhCN.dialog.restoreBody.replace('{name}', versionName) }}</p>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">
        {{ zhCN.app.cancel }}
      </button>
      <button v-if="!dirty" class="btn is-danger" :disabled="busy" @click="submit('overwrite')">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.restoreSubmit }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.choices {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
}

.choice {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-4);
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  text-align: left;
}

.choice:hover:not(:disabled) {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.choice.danger:hover:not(:disabled) {
  border-color: var(--danger);
  background: var(--danger-soft);
}

.choice-title {
  font-size: var(--fs-md);
  color: var(--fg-strong);
  font-weight: 600;
}

.choice.danger .choice-title {
  color: var(--danger);
}

.choice-hint {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
