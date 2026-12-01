<script setup lang="ts">
/**
 * Fills a Markdown template and copies the result to the clipboard.
 *
 * The source file is never written: the dialog reads it, renders a filled copy
 * in memory, and hands that copy to the clipboard. That keeps "produce a filled
 * document" and "edit the original" as separate actions, which is what the user
 * asked for and also avoids the whole class of accidental-overwrite bugs.
 */

import { computed, onMounted, ref } from 'vue'
import type { TemplateAnswers, TemplateDoc } from '@/utils/templateFill'
import { parseTemplate, renderTemplate } from '@/utils/templateFill'
import { closeDialog } from '../dialogState'
import { reportError, toastOk } from '@/stores/toast'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ assetId: string; relPath: string; name: string }>()

const loading = ref(true)
const error = ref<string | null>(null)
const doc = ref<TemplateDoc | null>(null)
const answers = ref<TemplateAnswers>({})
const preview = ref(false)

function answerFor(slotId: string) {
  if (!answers.value[slotId]) answers.value[slotId] = { picked: [], custom: {} }
  return answers.value[slotId]
}

function isPicked(slotId: string, optionId: string): boolean {
  return (answers.value[slotId]?.picked ?? []).includes(optionId)
}

function toggle(slotId: string, optionId: string, multi: boolean): void {
  const slot = doc.value?.slots.find((s) => s.id === slotId)
  const answer = answerFor(slotId)
  if (!slot) return
  if (multi) {
    answer.picked = answer.picked.includes(optionId)
      ? answer.picked.filter((id) => id !== optionId)
      : [...answer.picked, optionId]
  } else {
    answer.picked = answer.picked.includes(optionId) ? [] : [optionId]
  }
}

/** A blank custom option still counts as an unanswered slot. */
const complete = computed(() => {
  if (!doc.value) return false
  return doc.value.slots.every((slot) => {
    const answer = answers.value[slot.id]
    if (!answer || answer.picked.length === 0) return false
    return answer.picked.every((optionId) => {
      const option = slot.options.find((o) => o.id === optionId)
      return !option?.custom || (answer.custom[optionId] ?? '').trim().length > 0
    })
  })
})

const rendered = computed(() => (doc.value ? renderTemplate(doc.value, answers.value) : ''))

async function copy(): Promise<void> {
  if (!doc.value) return
  try {
    await navigator.clipboard.writeText(rendered.value)
    toastOk(zhCN.dialog.templateCopied)
    closeDialog()
  } catch (cause) {
    reportError(cause)
  }
}

onMounted(async () => {
  try {
    const api = await import('@/api/client')
    const session = await api.openEditSession(props.assetId)
    if (!parseTemplate(session.content).slots.length) {
      // The action is only offered for opted-in documents, but a file may have
      // changed on disk since the listing was read.
      error.value = zhCN.dialog.templateEmpty
      return
    }
    doc.value = parseTemplate(session.content)
    void api.closeEditSession(props.assetId).catch(() => undefined)
  } catch (cause) {
    error.value = cause instanceof Error ? cause.message : zhCN.dialog.templateReadFailed
    reportError(cause)
  } finally {
    loading.value = false
  }
})
</script>

<template>
  <DialogShell :title="zhCN.dialog.templateTitle(name)" :width="640" @close="closeDialog()">
    <p v-if="loading" class="state">{{ zhCN.dialog.templateReading }}</p>
    <p v-else-if="error" class="state error">{{ error }}</p>

    <template v-else-if="doc">
      <p class="hint">{{ zhCN.dialog.templateHint }}</p>

      <section v-for="slot in doc.slots" :key="slot.id" class="slot">
        <h3 class="slot-title">
          {{ slot.title }}
          <span class="badge tone-muted">
            {{ slot.mode === 'multi' ? zhCN.dialog.templateMulti : zhCN.dialog.templateSingle }}
          </span>
        </h3>
        <ul class="options">
          <li v-for="option in slot.options" :key="option.id" class="option">
            <label class="option-row">
              <input
                :type="slot.mode === 'multi' ? 'checkbox' : 'radio'"
                :name="slot.id"
                :checked="isPicked(slot.id, option.id)"
                @change="toggle(slot.id, option.id, slot.mode === 'multi')"
              />
              <span class="option-label">{{ option.label }}</span>
            </label>
            <input
              v-if="option.custom"
              class="custom-input"
              :value="answers[slot.id]?.custom[option.id] ?? ''"
              :placeholder="zhCN.dialog.templateCustomPlaceholder"
              :disabled="!isPicked(slot.id, option.id)"
              @input="answerFor(slot.id).custom[option.id] = ($event.target as HTMLInputElement).value"
            />
          </li>
        </ul>
      </section>

      <div v-if="preview" class="preview">
        <p class="preview-head">{{ zhCN.dialog.templatePreview }}</p>
        <pre class="preview-body">{{ rendered }}</pre>
      </div>

      <p v-if="!complete" class="hint">{{ zhCN.dialog.templateIncomplete }}</p>
    </template>

    <template #footer>
      <button class="btn" @click="preview = !preview">
        {{ preview ? zhCN.dialog.templateHidePreview : zhCN.dialog.templateShowPreview }}
      </button>
      <span class="grow" />
      <button class="btn" @click="closeDialog()">{{ zhCN.app.cancel }}</button>
      <button class="btn is-primary" :disabled="!doc || !complete" @click="copy">
        {{ zhCN.dialog.templateCopy }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.state {
  padding: var(--sp-4);
  color: var(--fg-muted);
}
.state.error {
  color: var(--danger);
}
.hint {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}
.slot {
  margin-bottom: var(--sp-4);
}
.slot-title {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-md);
  font-weight: 600;
}
.options {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}
.option-row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  cursor: pointer;
}
.custom-input {
  margin: var(--sp-1) 0 0 24px;
  width: calc(100% - 24px);
}
.preview {
  margin-top: var(--sp-4);
  border: 1px solid var(--border-subtle);
  border-radius: var(--r-md);
  overflow: hidden;
}
.preview-head {
  margin: 0;
  padding: var(--sp-2) var(--sp-3);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  border-bottom: 1px solid var(--border-subtle);
}
.preview-body {
  margin: 0;
  padding: var(--sp-3);
  max-height: 260px;
  overflow: auto;
  white-space: pre-wrap;
  word-break: break-word;
  font-size: var(--fs-sm);
}
.grow {
  flex: 1;
}
</style>
