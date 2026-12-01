<script setup lang="ts">
/**
 * Shared chrome for every modal: overlay, title bar, scrollable body, footer.
 * Esc and a backdrop click both close, which is what `keyboard.closeDialog`
 * promises. Focus moves to the first control so a dialog is usable from the
 * keyboard the moment it appears.
 */

import { onBeforeUnmount, onMounted, useTemplateRef } from 'vue'
import zhCN from '@/locales/zh-CN'

const props = withDefaults(
  defineProps<{
    title: string
    subtitle?: string
    width?: number
    /** Danger styling for destructive primary actions. */
    tone?: 'default' | 'danger'
    closable?: boolean
    /** Body stays compact (message-only confirms). */
    compact?: boolean
  }>(),
  { subtitle: '', width: 460, tone: 'default', closable: true, compact: false },
)

const emit = defineEmits<{ close: [] }>()

const panel = useTemplateRef<HTMLDivElement>('panel')
const titleId = `dialog-title-${Math.random().toString(36).slice(2, 9)}`

function onKeydown(event: KeyboardEvent): void {
  if (event.key !== 'Escape') return
  event.stopPropagation()
  if (props.closable) emit('close')
}

function onBackdrop(event: MouseEvent): void {
  if (event.target !== event.currentTarget) return
  if (props.closable) emit('close')
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown, true)
  const focusable = panel.value?.querySelector<HTMLElement>(
    'input:not([type="hidden"]), textarea, select, [data-autofocus]',
  )
  focusable?.focus()
})

onBeforeUnmount(() => {
  window.removeEventListener('keydown', onKeydown, true)
})
</script>

<template>
  <div class="overlay" role="presentation" @mousedown="onBackdrop">
    <div
      ref="panel"
      class="panel"
      :class="[`tone-${tone}`, { compact }]"
      role="dialog"
      aria-modal="true"
      :aria-labelledby="titleId"
      :style="{ width: `${width}px` }"
    >
      <header class="head">
        <div class="titles">
          <h2 :id="titleId" class="title">{{ title }}</h2>
          <p v-if="subtitle" class="subtitle">{{ subtitle }}</p>
        </div>
        <button v-if="closable" class="icon-btn" :title="zhCN.app.close" @click="emit('close')">✕</button>
      </header>

      <div class="body">
        <slot />
      </div>

      <footer v-if="$slots.footer" class="foot">
        <slot name="footer" />
      </footer>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: var(--z-modal);
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 8vh var(--sp-6) var(--sp-8);
  background: var(--bg-overlay);
  overflow: auto;
}

.panel {
  display: flex;
  flex-direction: column;
  max-height: 84vh;
  background: var(--bg-panel);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-lg);
  box-shadow: var(--shadow-lg);
  overflow: hidden;
}

.head {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-4);
  padding: var(--sp-5) var(--sp-5) var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
}

.titles {
  flex: 1;
  min-width: 0;
}

.title {
  font-size: var(--fs-lg);
  font-weight: 600;
  color: var(--fg-strong);
  line-height: var(--lh-tight);
}

.tone-danger .title {
  color: var(--danger);
}

.subtitle {
  margin-top: var(--sp-2);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  line-height: var(--lh-normal);
}

.body {
  padding: var(--sp-5);
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.compact .body {
  padding: var(--sp-5);
}

.foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: var(--sp-3);
  padding: var(--sp-4) var(--sp-5);
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-panel-2);
}
</style>
