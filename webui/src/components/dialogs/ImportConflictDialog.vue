<script setup lang="ts">
/**
 * Same-name import conflict (API.md §3: 409 + `{conflict:[...]}`).
 *
 * Nothing is ever overwritten here. The user either renames the incoming files
 * or cancels; the conflict list comes straight from `readImportConflict`.
 */

import { ref } from 'vue'
import * as api from '@/api/client'
import { readImportConflict } from '@/api/client'
import { reportError, toastOk } from '@/stores/toast'
import { refresh } from '@/stores/browser'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  dir: string
  files: File[]
  conflict: string[]
}>()

const emit = defineEmits<{ close: [] }>()

const busy = ref(false)

/** Renames clash as `name (2).ext`, then retries the whole import. */
function renamed(name: string, taken: Set<string>, attempt: number): string {
  const dot = name.lastIndexOf('.')
  const base = dot > 0 ? name.slice(0, dot) : name
  const ext = dot > 0 ? name.slice(dot) : ''
  const candidate = `${base} (${attempt})${ext}`
  return taken.has(candidate) ? renamed(name, taken, attempt + 1) : candidate
}

async function importRenamed(): Promise<void> {
  busy.value = true
  try {
    const taken = new Set(props.conflict)
    for (const file of props.files) {
      const target = taken.has(file.name) ? renamed(file.name, taken, 2) : file.name
      taken.add(target)
      const renamedFile = new File([file], target, { type: file.type })
      await api.importFiles([renamedFile], props.dir)
    }
    toastOk(zhCN.dialog.importDone.replace('{n}', String(props.files.length)))
    await refresh()
    emit('close')
  } catch (cause) {
    const still = readImportConflict(cause)
    reportError(still ? new Error(still.message ?? zhCN.dialog.importConflictBody) : cause)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <DialogShell
    :title="zhCN.dialog.importConflictTitle"
    :subtitle="zhCN.dialog.importConflictBody"
    :width="480"
    @close="emit('close')"
  >
    <ul class="names">
      <li v-for="name in conflict" :key="name" class="name mono truncate">{{ name }}</li>
    </ul>

    <p class="hint">{{ zhCN.dialog.importTarget }}：{{ dir || zhCN.tree.root }}</p>
    <p class="hint">{{ zhCN.dialog.importQueued.replace('{n}', String(files.length)) }}</p>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">
        {{ zhCN.dialog.importConflictCancel }}
      </button>
      <button class="btn is-primary" :disabled="busy" @click="importRenamed">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.importConflictRename }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.names {
  list-style: none;
  margin: 0;
  padding: var(--sp-2);
  max-height: 180px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.name {
  font-size: var(--fs-sm);
  color: var(--warn);
  padding: 2px var(--sp-2);
}
</style>
