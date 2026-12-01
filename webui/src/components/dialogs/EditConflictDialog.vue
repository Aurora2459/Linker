<script setup lang="ts">
/**
 * Save-conflict dialog (API.md §9: 409 + `current:{hash,content,revision}`).
 *
 * The user's buffer is never discarded implicitly: reload, overwrite the disk
 * copy explicitly, or write the buffer to a new file.
 */

import { ref } from 'vue'
import type { EditConflictAction } from '../dialogState'
import DialogShell from './DialogShell.vue'
import { summarize } from '@/utils/format'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  name: string
  relPath: string
  myContent: string
  theirContent: string
}>()

const emit = defineEmits<{
  resolve: [{ action: EditConflictAction; copyPath?: string }]
  close: []
}>()

const mode = ref<'choose' | 'save-as'>('choose')
const copyPath = ref('')

function choose(action: EditConflictAction): void {
  if (action === 'save-as') {
    // Suggest a sibling copy so the original is untouched.
    const dir = props.relPath.split('/').slice(0, -1).join('/')
    const name = props.relPath.split('/').pop() ?? props.name
    const dot = name.lastIndexOf('.')
    const base = dot > 0 ? name.slice(0, dot) : name
    const ext = dot > 0 ? name.slice(dot) : ''
    copyPath.value = dir
      ? `${dir}/${base} (${zhCN.dialog.conflictCopySuffix})${ext}`
      : `${base} (${zhCN.dialog.conflictCopySuffix})${ext}`
    mode.value = 'save-as'
    return
  }
  emit('resolve', { action })
}
</script>

<template>
  <DialogShell
    :title="zhCN.dialog.conflictTitle"
    :subtitle="zhCN.dialog.conflictBody"
    tone="danger"
    :width="620"
    @close="emit('close')"
  >
    <template v-if="mode === 'choose'">
      <div class="pair">
        <div class="side">
          <span class="side-title">{{ zhCN.dialog.conflictMyChanges }}</span>
          <pre class="preview mono">{{ summarize(myContent, 600) }}</pre>
        </div>
        <div class="side">
          <span class="side-title">{{ zhCN.dialog.conflictTheirChanges }}</span>
          <pre class="preview mono">{{ summarize(theirContent, 600) }}</pre>
        </div>
      </div>
    </template>

    <template v-else>
      <div class="field">
        <label for="copy-path">{{ zhCN.dialog.conflictSaveAsPath }}</label>
        <input id="copy-path" v-model="copyPath" class="mono" autocomplete="off" spellcheck="false" />
      </div>
    </template>

    <template #footer>
      <button class="btn is-ghost" @click="emit('close')">{{ zhCN.app.cancel }}</button>
      <template v-if="mode === 'choose'">
        <button class="btn" @click="choose('reload')">{{ zhCN.dialog.conflictReload }}</button>
        <button class="btn" @click="choose('save-as')">{{ zhCN.dialog.conflictSaveAs }}</button>
        <button class="btn is-danger" @click="choose('overwrite')">
          {{ zhCN.dialog.conflictOverwrite }}
        </button>
      </template>
      <template v-else>
        <button class="btn is-ghost" @click="mode = 'choose'">{{ zhCN.app.back }}</button>
        <button
          class="btn is-primary"
          :disabled="!copyPath.trim()"
          @click="emit('resolve', { action: 'save-as', copyPath: copyPath.trim() })"
        >
          {{ zhCN.app.save }}
        </button>
      </template>
    </template>
  </DialogShell>
</template>

<style scoped>
.pair {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--sp-3);
}

.side {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  min-width: 0;
}

.side-title {
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  font-weight: 500;
}

.preview {
  margin: 0;
  padding: var(--sp-3);
  max-height: 200px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-code);
  font-size: var(--fs-xs);
  line-height: var(--lh-normal);
  white-space: pre-wrap;
  word-break: break-word;
  color: var(--fg-muted);
}
</style>
