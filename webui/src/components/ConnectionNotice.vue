<script setup lang="ts">
/**
 * 后端断开时的弹窗提示。
 *
 * 用遮罩式提示而非 toast：连接断了以后每个操作都会失败，继续留在界面上
 * 编辑只会让人以为改动被保存了。恢复连接后自动消失。
 */

import { computed } from 'vue'
import { retryConnection, useConnection } from '@/stores/connection'
import zhCN from '@/locales/zh-CN'

const { state, failures } = useConnection()

const visible = computed(() => state.value === 'offline')

/** 首次断开与持续断开给不同的措辞，避免一断就喊"服务已崩溃"。 */
const body = computed(() =>
  failures.value <= 1 ? zhCN.connection.lostBody : zhCN.connection.persistBody,
)
</script>

<template>
  <div v-if="visible" class="scrim" role="alertdialog" aria-live="assertive">
    <div class="card">
      <h2 class="title">{{ zhCN.connection.lostTitle }}</h2>
      <p class="body">{{ body }}</p>
      <p class="hint">{{ zhCN.connection.recoverHint }}</p>
      <div class="row">
        <button class="btn" @click="retryConnection">{{ zhCN.connection.retry }}</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.scrim {
  position: fixed;
  inset: 0;
  z-index: 60;
  display: flex;
  align-items: center;
  justify-content: center;
  background: rgba(0, 0, 0, 0.55);
  backdrop-filter: blur(1px);
}

.card {
  width: min(440px, calc(100vw - 48px));
  padding: var(--sp-5);
  border-radius: var(--r-md);
  background: var(--bg-panel);
  border: 1px solid var(--border-subtle);
  box-shadow: 0 12px 32px rgba(0, 0, 0, 0.35);
}

.title {
  margin: 0 0 var(--sp-3);
  font-size: var(--fs-lg);
  font-weight: 600;
  color: var(--fg-strong);
}

.body {
  margin: 0 0 var(--sp-2);
  font-size: var(--fs-md);
  color: var(--fg);
  line-height: 1.6;
}

.hint {
  margin: 0 0 var(--sp-4);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  line-height: 1.6;
}

.row {
  display: flex;
  justify-content: flex-end;
}
</style>
