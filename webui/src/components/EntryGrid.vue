<script setup lang="ts">
/**
 * Thumbnail grid. Images go through `api.thumbUrl` (server-rendered JPEG, so
 * the browser never decodes a huge original); everything else shows a kind
 * glyph plus the file name, which keeps unknown formats fully manageable.
 */

import { reactive } from 'vue'
import type { Entry } from '@/api/types'
import * as api from '@/api/client'
import { tagChipStyle } from '@/stores/tags'
import { assetState, kindGlyph } from './assetState'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  entries: Entry[]
  selectedPaths: string[]
  focusIndex: number
  /** Predicate marking cards whose tags are currently highlighted. */
  highlighted?: (entry: Entry) => boolean
  /** True while a highlight filter is active; non-matching cards fade back. */
  dimOthers?: boolean
}>()

const emit = defineEmits<{
  activate: [entry: Entry]
  select: [entry: Entry, event: MouseEvent]
  context: [entry: Entry, event: MouseEvent]
}>()

/** Assets whose thumbnail request failed must fall back to the kind glyph. */
const failed = reactive<Record<string, boolean>>({})

function isSelected(entry: Entry): boolean {
  return props.selectedPaths.includes(entry.relPath)
}

function thumbFor(entry: Entry): string | null {
  if (entry.isDir || entry.kind !== 'image' || !entry.assetId) return null
  if (failed[entry.assetId]) return null
  return api.thumbUrl(entry.assetId, 256)
}

function onError(entry: Entry): void {
  if (entry.assetId) failed[entry.assetId] = true
}
</script>

<template>
  <div class="grid" role="listbox" :aria-label="zhCN.browser.grid">
    <div
      v-for="(entry, index) in entries"
      :key="entry.relPath"
      class="card"
      :class="{
        selected: isSelected(entry),
        focused: index === focusIndex,
        missing: entry.status === 'missing',
        highlighted: highlighted?.(entry) ?? false,
        dimmed: dimOthers && !(highlighted?.(entry) ?? false),
      }"
      role="option"
      :aria-selected="isSelected(entry)"
      :title="entry.relPath"
      @click="emit('select', entry, $event)"
      @dblclick="emit('activate', entry)"
      @contextmenu.prevent="emit('context', entry, $event)"
    >
      <div class="thumb">
        <img
          v-if="thumbFor(entry)"
          :src="thumbFor(entry) ?? ''"
          :alt="entry.name"
          loading="lazy"
          draggable="false"
          @error="onError(entry)"
        />
        <span v-else class="thumb-glyph">{{ kindGlyph(entry.kind) }}</span>

        <span v-if="entry.status && !entry.isDir && entry.status !== 'present'" class="corner">
          <span class="badge" :class="`tone-${assetState(entry).tone}`">
            {{ assetState(entry).label }}
          </span>
        </span>
        <span v-else-if="!entry.isDir && !entry.versioned" class="corner">
          <span class="badge tone-muted">{{ zhCN.status.unversioned }}</span>
        </span>
      </div>

      <div class="meta">
        <span class="name truncate">{{ entry.name }}</span>
        <span class="sub">
          <span v-if="!entry.isDir && entry.versionCount > 0" class="count mono">
            v{{ entry.versionCount }}
          </span>
          <span
            v-for="tag in entry.tags.slice(0, 2)"
            :key="tag"
            class="chip"
            :style="tagChipStyle(tag)"
          >
            {{ tag }}
          </span>
        </span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(148px, 1fr));
  gap: var(--sp-4);
  padding: var(--sp-5);
}

.card {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-2);
  border: 1px solid transparent;
  border-radius: var(--r-md);
  cursor: default;
  min-width: 0;
}

.card:hover {
  background: var(--bg-hover);
}

.card.selected {
  background: var(--bg-selected);
  border-color: var(--accent);
}

.card.focused {
  border-color: var(--accent);
}

/* Tag highlight: an outline plus a corner bar, distinct from the solid
   selected background so "matched by tag" and "selected" never read alike. */
.card.highlighted {
  border-color: var(--warn);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
}

.card.highlighted::after {
  content: '';
  position: absolute;
  inset: 0 auto auto 0;
  width: 0;
  height: 0;
  border-top: 18px solid var(--warn);
  border-right: 18px solid transparent;
  pointer-events: none;
}

.card.highlighted .name {
  font-weight: 600;
}

/* Same idea as the list view: non-matching cards recede while a tag highlight
   is active, and come back on hover or when actually selected. */
.card.dimmed {
  opacity: 0.4;
}

.card.dimmed:hover,
.card.dimmed.selected,
.card.dimmed.focused {
  opacity: 1;
}

.thumb {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  aspect-ratio: 4 / 3;
  border-radius: var(--r-sm);
  background: var(--bg-panel-2);
  overflow: hidden;
}

.thumb img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.thumb-glyph {
  font-size: 30px;
  opacity: 0.55;
}

.card.missing .thumb {
  opacity: 0.45;
  border: 1px dashed var(--danger);
}

.corner {
  position: absolute;
  left: var(--sp-2);
  bottom: var(--sp-2);
  max-width: calc(100% - 2 * var(--sp-2));
  overflow: hidden;
}

.meta {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  padding: 0 var(--sp-1);
}

.name {
  font-size: var(--fs-sm);
  color: var(--fg);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.sub {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  min-height: 16px;
  overflow: hidden;
}

.count {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  flex: none;
}
</style>
