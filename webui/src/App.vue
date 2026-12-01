<script setup lang="ts">
/**
 * Top-level phase switch. A failed status call can never leave a blank page:
 * `stores/project` resolves to `error` with a real, localized message.
 */

import { onMounted, ref } from 'vue'
import AppShell from '@/components/AppShell.vue'
import ToastHost from '@/components/ToastHost.vue'
import zhCN from '@/locales/zh-CN'
import {
  loadRecent,
  loadStatus,
  openProjectByPath,
  pickAndOpenProject,
  useProject,
} from '@/stores/project'

const { phase, recent, error, busy } = useProject()

const manualPath = ref('')
const showManual = ref(false)

onMounted(async () => {
  await loadStatus()
  if (phase.value === 'no-project') await loadRecent()
})

async function retry(): Promise<void> {
  await loadStatus()
  if (phase.value === 'no-project') await loadRecent()
}

async function openByPicker(): Promise<void> {
  await pickAndOpenProject()
}

async function openManual(): Promise<void> {
  const path = manualPath.value.trim()
  if (!path) return
  await openProjectByPath(path)
}

function openRecent(path: string): void {
  void openProjectByPath(path)
}
</script>

<template>
  <div class="app-root">
    <!-- loading -->
    <div v-if="phase === 'loading'" class="screen center">
      <span class="spinner" />
      <p class="loading-text">{{ zhCN.app.loading }}</p>
    </div>

    <!-- error -->
    <div v-else-if="phase === 'error'" class="screen center">
      <div class="card error-card" role="alert">
        <h1 class="card-title">{{ error?.title ?? zhCN.error.title }}</h1>
        <p class="card-body">{{ error?.message ?? zhCN.error.unexpectedBody }}</p>
        <p v-if="error?.code" class="code mono">{{ zhCN.error.detail }}: {{ error.code }}</p>
        <div class="row">
          <button class="btn is-primary" @click="retry">{{ zhCN.app.retry }}</button>
        </div>
      </div>
    </div>

    <!-- no project -->
    <div v-else-if="phase === 'no-project'" class="screen center">
      <div class="card entry-card">
        <header class="entry-head">
          <h1 class="app-name">{{ zhCN.app.name }}</h1>
          <p class="tagline">{{ zhCN.app.tagline }}</p>
        </header>

        <h2 class="card-title">{{ zhCN.entry.title }}</h2>
        <p class="card-body">{{ zhCN.entry.subtitle }}</p>

        <div class="row">
          <button class="btn is-primary" :disabled="busy" @click="openByPicker">
            <span v-if="busy" class="spinner" />
            {{ busy ? zhCN.entry.pickerBusy : zhCN.entry.open }}
          </button>
          <button class="btn is-ghost" @click="showManual = !showManual">
            {{ zhCN.entry.manualPath }}
          </button>
        </div>

        <form v-if="showManual" class="row" @submit.prevent="openManual">
          <input
            v-model="manualPath"
            class="path-input"
            :placeholder="zhCN.entry.manualPathPlaceholder"
            autocomplete="off"
            spellcheck="false"
          />
          <button class="btn" type="submit" :disabled="!manualPath.trim() || busy">
            {{ zhCN.entry.openByPath }}
          </button>
        </form>

        <section class="recent">
          <h3 class="recent-title">{{ zhCN.entry.recent }}</h3>
          <p v-if="recent.length === 0" class="hint">{{ zhCN.entry.recentEmpty }}</p>
          <ul v-else class="recent-list">
            <li v-for="item in recent" :key="item.path">
              <button class="recent-item" :disabled="busy" @click="openRecent(item.path)">
                <span class="recent-name truncate">{{ item.name }}</span>
                <span class="recent-path truncate mono">{{ item.path }}</span>
                <span v-if="item.exists === false" class="badge tone-danger">
                  {{ zhCN.entry.missingFolder }}
                </span>
              </button>
            </li>
          </ul>
        </section>

        <footer class="entry-foot">
          <strong>{{ zhCN.entry.noteTitle }}</strong>
          <p class="hint">{{ zhCN.entry.noteBody }}</p>
        </footer>
      </div>
    </div>

    <!-- ready -->
    <AppShell v-else />

    <ToastHost />
  </div>
</template>

<style scoped>
.app-root {
  height: 100%;
}

.screen {
  height: 100%;
}

.center {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-direction: column;
  gap: var(--sp-5);
  padding: var(--sp-8);
}

.loading-text {
  color: var(--fg-muted);
  font-size: var(--fs-md);
}

.card {
  width: min(620px, 100%);
  max-height: 100%;
  overflow: auto;
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  padding: var(--sp-8);
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: var(--r-xl);
  box-shadow: var(--shadow-md);
}

.error-card {
  border-color: var(--danger);
}

.card-title {
  font-size: var(--fs-xl);
  font-weight: 600;
  color: var(--fg-strong);
}

.card-body {
  font-size: var(--fs-md);
  color: var(--fg-muted);
  line-height: var(--lh-relaxed);
}

.code {
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}

.row {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  flex-wrap: wrap;
}

.path-input {
  flex: 1;
  min-width: 200px;
}

.entry-head {
  display: flex;
  align-items: baseline;
  gap: var(--sp-4);
  padding-bottom: var(--sp-3);
  border-bottom: 1px solid var(--border-subtle);
}

.app-name {
  font-size: var(--fs-2xl);
  font-weight: 700;
  letter-spacing: 0.02em;
  color: var(--fg-strong);
}

.tagline {
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}

.recent {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.recent-title {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: none;
}

.recent-list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
}

.recent-item {
  display: grid;
  grid-template-columns: auto 1fr auto;
  align-items: center;
  gap: var(--sp-3);
  width: 100%;
  padding: var(--sp-3) var(--sp-4);
  border-radius: var(--r-md);
  text-align: left;
}

.recent-item:hover:not(:disabled) {
  background: var(--bg-hover);
}

.recent-name {
  font-size: var(--fs-md);
  color: var(--fg);
  font-weight: 500;
}

.recent-path {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.entry-foot {
  margin-top: var(--sp-2);
  padding-top: var(--sp-4);
  border-top: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}
</style>
