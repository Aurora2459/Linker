<script setup lang="ts">
/**
 * Manual rebind: point an existing asset at a new path.
 *
 * BEHAVIOR §1: Linker never transfers identity by guessing. Candidates are
 * shown so the user can confirm, but nothing is bound without this dialog.
 */

import { ref } from 'vue'
import type { RebindCandidate } from '@/api/types'
import * as api from '@/api/client'
import { reloadCurrent } from '@/stores/asset'
import { refresh } from '@/stores/browser'
import { reportError, toastOk } from '@/stores/toast'
import { closeDialog } from '../dialogState'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  assetId: string
  name: string
  candidates: RebindCandidate[]
}>()

const path = ref('')
const busy = ref(false)
const errorText = ref<string | null>(null)

async function submit(): Promise<void> {
  const target = path.value.trim()
  if (!target) return
  busy.value = true
  errorText.value = null
  try {
    await api.rebindAsset(props.assetId, target)
    toastOk(zhCN.dialog.rebindSuccess)
    await reloadCurrent()
    await refresh()
    closeDialog()
  } catch (cause) {
    errorText.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    busy.value = false
  }
}

async function dismiss(): Promise<void> {
  busy.value = true
  try {
    await api.dismissRebind(props.assetId)
    await reloadCurrent()
    closeDialog()
  } catch (cause) {
    reportError(cause)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <DialogShell
    :title="zhCN.dialog.rebindTitle"
    :subtitle="zhCN.dialog.rebindBody.replace('{name}', name)"
    :width="500"
    @close="closeDialog()"
  >
    <div v-if="candidates.length > 0" class="candidates">
      <p class="hint">{{ zhCN.detail.rebindCandidatesHint }}</p>
      <button
        v-for="candidate in candidates"
        :key="candidate.id"
        class="candidate"
        :class="{ active: path === candidate.relPath }"
        @click="path = candidate.relPath"
      >
        <span class="truncate mono">{{ candidate.relPath }}</span>
        <span class="hint">{{ candidate.reason }}</span>
      </button>
    </div>

    <div class="field">
      <label for="rebind-path">{{ zhCN.detail.path }}</label>
      <input
        id="rebind-path"
        v-model="path"
        class="mono"
        :placeholder="zhCN.entry.manualPathPlaceholder"
        autocomplete="off"
        spellcheck="false"
      />
    </div>

    <p v-if="errorText" class="error">{{ errorText }}</p>

    <template #footer>
      <button v-if="candidates.length > 0" class="btn is-ghost" :disabled="busy" @click="dismiss">
        {{ zhCN.detail.dismissCandidates }}
      </button>
      <button class="btn is-ghost" :disabled="busy" @click="closeDialog()">
        {{ zhCN.app.cancel }}
      </button>
      <button class="btn is-primary" :disabled="busy || !path.trim()" @click="submit">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.rebindSubmit }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.candidates {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.candidate {
  display: flex;
  flex-direction: column;
  gap: 1px;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  text-align: left;
  font-size: var(--fs-sm);
}

.candidate.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
