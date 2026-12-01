<script setup lang="ts">
/**
 * Integrity report (API.md §1 `/api/project/integrity`).
 *
 * Cleanup only ever touches `.linker/tmp` (the API only exposes that), and it
 * asks first: the published objects are never in scope.
 */

import { onMounted, ref } from 'vue'
import type { IntegrityReport } from '@/api/types'
import { fetchIntegrity, cleanupIntegrity } from '@/stores/project'
import { closeDialog } from '../dialogState'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ report: IntegrityReport | null }>()

const report = ref<IntegrityReport | null>(props.report)
const loading = ref(false)
const busy = ref(false)
const confirmCleanup = ref(false)

const body = () => {
  const current = report.value
  return zhCN.dialog.settingsIntegrityBody
    .replace('{objects}', String(current?.orphan_objects ?? 0))
    .replace('{tmp}', String(current?.orphan_tmp ?? 0))
    .replace('{journal}', String(current?.pending_journal ?? 0))
}

async function load(): Promise<void> {
  loading.value = true
  try {
    report.value = await fetchIntegrity()
  } finally {
    loading.value = false
  }
}

async function cleanup(): Promise<void> {
  busy.value = true
  try {
    const ok = await cleanupIntegrity()
    if (ok) await load()
    confirmCleanup.value = false
  } finally {
    busy.value = false
  }
}

onMounted(() => {
  if (!report.value) void load()
})
</script>

<template>
  <DialogShell :title="zhCN.dialog.settingsIntegrity" :width="460" @close="closeDialog()">
    <p v-if="loading" class="state">{{ zhCN.app.loading }}</p>
    <p v-else class="body-text">{{ body() }}</p>

    <p class="hint">{{ zhCN.dialog.settingsIntegrityHint }}</p>

    <div v-if="confirmCleanup" class="confirm">
      <p class="warn-text">{{ zhCN.dialog.deletePermanentWarning }}</p>
      <div class="row">
        <button class="btn is-sm is-ghost" :disabled="busy" @click="confirmCleanup = false">
          {{ zhCN.app.cancel }}
        </button>
        <button class="btn is-sm is-danger" :disabled="busy" @click="cleanup">
          <span v-if="busy" class="spinner" />
          {{ zhCN.dialog.settingsIntegrityCleanup }}
        </button>
      </div>
    </div>

    <button v-else class="btn is-sm" :disabled="busy || loading" @click="confirmCleanup = true">
      {{ zhCN.dialog.settingsIntegrityCleanup }}
    </button>

    <template #footer>
      <button class="btn is-ghost" :disabled="loading" @click="load">{{ zhCN.app.refresh }}</button>
      <button class="btn is-primary" @click="closeDialog()">{{ zhCN.app.done }}</button>
    </template>
  </DialogShell>
</template>

<style scoped>
.body-text {
  font-size: var(--fs-md);
  color: var(--fg);
  line-height: var(--lh-relaxed);
}

.state {
  font-size: var(--fs-md);
  color: var(--fg-muted);
}

.confirm {
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border-radius: var(--r-md);
  border: 1px solid var(--danger);
  background: var(--danger-soft);
}

.warn-text {
  font-size: var(--fs-sm);
  color: var(--danger);
}

.row {
  display: flex;
  gap: var(--sp-2);
}
</style>
