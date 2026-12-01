<script setup lang="ts">
/** Toast queue renderer. Errors are sticky and carry the server's code. */

import { dismiss, toasts } from '@/stores/toast'
import zhCN from '@/locales/zh-CN'
</script>

<template>
  <div class="toast-host">
    <TransitionGroup name="toast">
      <div
        v-for="toast in toasts"
        :key="toast.id"
        class="toast"
        :class="`tone-${toast.tone}`"
        role="status"
      >
        <div class="toast-text">
          <p class="toast-msg">{{ toast.message }}</p>
          <p v-if="toast.detail" class="toast-detail mono">{{ toast.detail }}</p>
        </div>
        <button class="icon-btn top" :title="zhCN.app.close" @click="dismiss(toast.id)">✕</button>
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toast-host {
  position: fixed;
  right: var(--sp-5);
  bottom: var(--sp-8);
  z-index: var(--z-toast);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  max-width: 380px;
  pointer-events: none;
}

.toast {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-3);
  padding: var(--sp-3) var(--sp-3) var(--sp-3) var(--sp-5);
  border-radius: var(--r-lg);
  background: var(--bg-raised);
  border: 1px solid var(--border-strong);
  border-left-width: 3px;
  box-shadow: var(--shadow-md);
  pointer-events: auto;
}

.toast.tone-ok {
  border-left-color: var(--ok);
}

.toast.tone-danger {
  border-left-color: var(--danger);
}

.toast.tone-warn {
  border-left-color: var(--warn);
}

.toast.tone-info {
  border-left-color: var(--info);
}

.toast-text {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.toast-msg {
  font-size: var(--fs-md);
  color: var(--fg-strong);
  word-break: break-word;
}

.toast-detail {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.top {
  align-self: flex-start;
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity var(--dur) var(--ease), transform var(--dur) var(--ease);
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(8px);
}
</style>
