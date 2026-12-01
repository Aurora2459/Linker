<script setup lang="ts">
/**
 * Version history list.
 *
 * Viewing a version only changes what the preview shows; `restore` is a
 * separate, explicitly dangerous action (docs/BEHAVIOR.md §2). Export and
 * metadata edits never touch the working file.
 */

import type { VersionInfo } from '@/api/types'
import * as api from '@/api/client'
import { formatBytes, formatRelativeTime } from '@/utils/format'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  versions: VersionInfo[]
  /** Currently displayed version (view state only). */
  shownVersionId: string | null
  /** Working file differs from its baseline: restore must ask how to proceed. */
  dirty: boolean
  /** A historical version is being shown, so the panel is read-only. */
  readOnly: boolean
}>()

const emit = defineEmits<{
  view: [version: VersionInfo | null]
  restore: [version: VersionInfo]
  editMeta: [version: VersionInfo]
  remove: [version: VersionInfo]
}>()

function isShown(version: VersionInfo): boolean {
  return props.shownVersionId === version.id
}

function exportVersion(version: VersionInfo): void {
  // Download is a plain navigation; the server sets Content-Disposition.
  window.location.href = api.versionDownloadUrl(version.id)
}
</script>

<template>
  <section class="versions">
    <header class="head">
      <h3 class="title">{{ zhCN.detail.versionHistory }}</h3>
      <span class="count mono">{{ zhCN.detail.versionCount.replace('{n}', String(versions.length)) }}</span>
    </header>

    <button class="working-row" :class="{ active: shownVersionId === null }" @click="emit('view', null)">
      <span class="working-glyph">◉</span>
      <span class="working-text">
        <span class="name">{{ zhCN.detail.working }}</span>
        <span class="hint">{{ zhCN.detail.workingHint }}</span>
      </span>
      <span v-if="dirty" class="badge tone-warn">{{ zhCN.status.modified }}</span>
    </button>

    <p v-if="versions.length === 0" class="empty">
      <span>{{ zhCN.detail.versionEmpty }}</span>
      <span class="hint">{{ zhCN.detail.versionEmptyHint }}</span>
    </p>

    <ul v-else class="list">
      <li
        v-for="version in versions"
        :key="version.id"
        class="item"
        :class="{ active: isShown(version) }"
      >
        <button class="item-main" @click="emit('view', version)">
          <span class="dot-col">
            <span class="dot" />
          </span>
          <span class="item-text">
            <span class="name truncate" :title="version.displayName">{{ version.displayName }}</span>
            <span class="meta">
              <span>{{ formatRelativeTime(version.createdAt) }}</span>
              <span class="sep">·</span>
              <span class="mono">{{ formatBytes(version.size) }}</span>
            </span>
            <span v-if="version.note" class="note truncate" :title="version.note">{{ version.note }}</span>
          </span>
        </button>

        <div class="item-actions">
          <button class="mini" :title="zhCN.detail.view" @click="emit('view', version)">👁</button>
          <button class="mini" :title="zhCN.detail.exportCopy" @click="exportVersion(version)">⤓</button>
          <button class="mini" :title="zhCN.detail.editMeta" @click="emit('editMeta', version)">✎</button>
          <button
            class="mini"
            :title="readOnly ? zhCN.preview.readOnlyVersionHint : zhCN.detail.restore"
            :disabled="readOnly"
            @click="emit('restore', version)"
          >
            ↺
          </button>
          <button class="mini danger" :title="zhCN.detail.deleteVersion" @click="emit('remove', version)">
            🗑
          </button>
        </div>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.versions {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: var(--sp-3);
}

.title {
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.03em;
}

.count {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.working-row {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  padding: var(--sp-3);
  border-radius: var(--r-md);
  border: 1px solid var(--border-subtle);
  text-align: left;
  width: 100%;
}

.working-row:hover {
  background: var(--bg-hover);
}

.working-row.active {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.working-glyph {
  color: var(--accent);
  font-size: var(--fs-sm);
  flex: none;
}

.working-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
  flex: 1;
}

.name {
  font-size: var(--fs-md);
  color: var(--fg);
  font-weight: 500;
}

.hint {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.empty {
  display: flex;
  flex-direction: column;
  gap: var(--sp-1);
  padding: var(--sp-3);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.list {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.item {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  border-radius: var(--r-md);
  border: 1px solid transparent;
}

.item:hover {
  background: var(--bg-hover);
}

.item.active {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.item-main {
  display: flex;
  align-items: flex-start;
  gap: var(--sp-3);
  flex: 1;
  min-width: 0;
  padding: var(--sp-3) var(--sp-2) var(--sp-3) var(--sp-3);
  text-align: left;
}

.dot-col {
  padding-top: 4px;
  flex: none;
}

.dot {
  display: block;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--border-strong);
}

.item.active .dot {
  background: var(--accent);
}

.item-text {
  display: flex;
  flex-direction: column;
  gap: 1px;
  min-width: 0;
  flex: 1;
}

.meta {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.sep {
  opacity: 0.6;
}

.note {
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  margin-top: 1px;
}

.item-actions {
  display: flex;
  align-items: center;
  gap: 1px;
  padding-right: var(--sp-2);
  flex: none;
  opacity: 0;
}

.item:hover .item-actions,
.item.active .item-actions {
  opacity: 1;
}

.mini {
  width: 20px;
  height: 20px;
  border-radius: var(--r-sm);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.mini:hover:not(:disabled) {
  background: var(--bg-active);
  color: var(--fg-strong);
}

.mini:disabled {
  opacity: 0.3;
  cursor: default;
}

.mini.danger:hover {
  color: var(--danger);
}
</style>
