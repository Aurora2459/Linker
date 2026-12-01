<script setup lang="ts">
/**
 * Generic confirm dialog: a message plus a primary action.
 * Used for delete, restore-with-clean-file, version delete, close project.
 */

import zhCN from '@/locales/zh-CN'
import DialogShell from './DialogShell.vue'

withDefaults(
  defineProps<{
    title: string
    body?: string
    confirmLabel?: string
    cancelLabel?: string
    danger?: boolean
    busy?: boolean
    confirmDisabled?: boolean
  }>(),
  {
    body: '',
    confirmLabel: zhCN.app.confirm,
    cancelLabel: zhCN.app.cancel,
    danger: false,
    busy: false,
    confirmDisabled: false,
  },
)

const emit = defineEmits<{ confirm: []; close: [] }>()
</script>

<template>
  <DialogShell
    :title="title"
    :tone="danger ? 'danger' : 'default'"
    :width="420"
    compact
    @close="emit('close')"
  >
    <slot>
      <p v-if="body" class="message">{{ body }}</p>
    </slot>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">{{ cancelLabel }}</button>
      <button
        class="btn"
        :class="danger ? 'is-danger' : 'is-primary'"
        :disabled="busy || confirmDisabled"
        @click="emit('confirm')"
      >
        <span v-if="busy" class="spinner" />
        {{ confirmLabel }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.message {
  font-size: var(--fs-md);
  color: var(--fg);
  line-height: var(--lh-relaxed);
  white-space: pre-wrap;
}
</style>
