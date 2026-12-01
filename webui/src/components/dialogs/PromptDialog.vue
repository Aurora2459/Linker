<script setup lang="ts">
/**
 * Generic single-field prompt: new folder, rename, save-version name+note,
 * version metadata edit, move destination.
 *
 * The caller owns the async work; `busy` and `errorText` are controlled so a
 * failed submit keeps the dialog open with the reason visible.
 */

import { ref } from 'vue'
import zhCN from '@/locales/zh-CN'
import DialogShell from './DialogShell.vue'

const props = withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    label: string
    placeholder?: string
    initial?: string
    confirmLabel?: string
    /** Secondary optional field (note / description). */
    noteLabel?: string
    notePlaceholder?: string
    initialNote?: string
    busy?: boolean
    errorText?: string | null
    hint?: string
    required?: boolean
  }>(),
  {
    subtitle: '',
    placeholder: '',
    initial: '',
    confirmLabel: zhCN.app.confirm,
    noteLabel: '',
    notePlaceholder: '',
    initialNote: '',
    busy: false,
    errorText: null,
    hint: '',
    required: true,
  },
)

const emit = defineEmits<{
  submit: [{ value: string; note: string }]
  close: []
}>()

const value = ref(props.initial)
const note = ref(props.initialNote)

function submit(): void {
  const trimmed = value.value.trim()
  if (props.required && !trimmed) return
  emit('submit', { value: trimmed, note: note.value.trim() })
}
</script>

<template>
  <DialogShell :title="title" :subtitle="subtitle" :width="460" @close="emit('close')">
    <form class="form" @submit.prevent="submit">
      <div class="field">
        <label for="prompt-value">{{ label }}</label>
        <input
          id="prompt-value"
          v-model="value"
          :placeholder="placeholder"
          autocomplete="off"
          spellcheck="false"
        />
      </div>

      <p v-if="hint" class="hint">{{ hint }}</p>

      <div v-if="noteLabel" class="field">
        <label for="prompt-note">{{ noteLabel }}</label>
        <textarea id="prompt-note" v-model="note" :placeholder="notePlaceholder" rows="3" />
      </div>

      <p v-if="errorText" class="error">{{ errorText }}</p>
    </form>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">{{ zhCN.app.cancel }}</button>
      <button
        class="btn is-primary"
        :disabled="busy || (required && !value.trim())"
        @click="submit"
      >
        <span v-if="busy" class="spinner" />
        {{ confirmLabel }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.form {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
