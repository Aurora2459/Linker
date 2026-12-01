<script setup lang="ts">
/**
 * List view row renderer (name / size / mtime / status / tags / versions).
 *
 * Keyboard focus lives in `stores/browser` (`focusIndex`), so arrow keys move
 * one shared cursor rather than per-row local state.
 */

import type { Entry } from '@/api/types'
import { tagChipStyle } from '@/stores/tags'
import { assetState, kindGlyph } from './assetState'
import { formatBytes, formatRelativeTime } from '@/utils/format'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  entries: Entry[]
  selectedPaths: string[]
  focusIndex: number
  /** Predicate marking rows whose tags are currently highlighted. */
  highlighted?: (entry: Entry) => boolean
  /** True while a highlight filter is active; non-matching rows fade back. */
  dimOthers?: boolean
}>()

const emit = defineEmits<{
  activate: [entry: Entry]
  select: [entry: Entry, event: MouseEvent]
  context: [entry: Entry, event: MouseEvent]
}>()

function stateOf(entry: Entry) {
  return assetState(entry)
}

function isSelected(entry: Entry): boolean {
  return props.selectedPaths.includes(entry.relPath)
}
</script>

<template>
  <ul class="rows" role="listbox" :aria-label="zhCN.browser.list">
    <li
      v-for="(entry, index) in entries"
      :key="entry.relPath"
      class="row"
      :class="{
        selected: isSelected(entry),
        focused: index === focusIndex,
        dir: entry.isDir,
        missing: entry.status === 'missing',
        highlighted: highlighted?.(entry) ?? false,
        dimmed: dimOthers && !(highlighted?.(entry) ?? false),
      }"
      role="option"
      :aria-selected="isSelected(entry)"
      @click="emit('select', entry, $event)"
      @dblclick="emit('activate', entry)"
      @contextmenu.prevent="emit('context', entry, $event)"
    >
      <span class="cell name truncate" :title="entry.relPath">
        <span class="glyph">{{ kindGlyph(entry.kind) }}</span>
        <span class="name-text truncate">{{ entry.name }}</span>
      </span>

      <span class="cell size mono">{{ entry.isDir ? '—' : formatBytes(entry.size) }}</span>

      <span class="cell mtime">{{ formatRelativeTime(entry.mtimeMs) }}</span>

      <span class="cell status">
        <span v-if="!entry.isDir" class="badge" :class="`tone-${stateOf(entry).tone}`">
          {{ stateOf(entry).label }}
        </span>
      </span>

      <span class="cell versions mono">
        {{ entry.isDir ? '' : entry.versionCount }}
      </span>

      <span class="cell tags">
        <span
          v-for="tag in entry.tags.slice(0, 3)"
          :key="tag"
          class="chip"
          :style="tagChipStyle(tag)"
        >
          {{ tag }}
        </span>
        <span v-if="entry.tags.length > 3" class="chip">+{{ entry.tags.length - 3 }}</span>
      </span>
    </li>
  </ul>
</template>

<style scoped>
.rows {
  list-style: none;
  margin: 0;
  padding: 0;
}

.row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 84px 108px 92px 56px minmax(0, 160px);
  align-items: center;
  gap: var(--sp-3);
  height: 28px;
  padding: 0 var(--sp-4);
  border-bottom: 1px solid var(--border-subtle);
  cursor: default;
  font-size: var(--fs-md);
  color: var(--fg);
}

.row:hover {
  background: var(--bg-hover);
}

.row.selected {
  background: var(--bg-selected);
}

.row.selected:hover {
  background: var(--bg-selected-hover);
}

.row.focused {
  box-shadow: inset 2px 0 0 var(--accent);
}

/* Tag highlight: keeps every row visible and only marks matches, so the folder
   does not disappear the way it does under an actual tag filter. The left bar
   is inset so it stacks with `.focused` instead of replacing it. */
.row.highlighted {
  box-shadow: inset 3px 0 0 var(--warn);
  background: color-mix(in srgb, var(--warn) 12%, transparent);
}

.row.highlighted.focused {
  box-shadow: inset 3px 0 0 var(--warn), inset 6px 0 0 var(--accent);
}

.row.highlighted .name-text {
  font-weight: 600;
}

/* While a tag highlight is active the rest of the folder recedes instead of
   competing for attention. Opacity, not colour, so it composes with selected /
   focused / missing; hover restores full strength so nothing becomes unusable. */
.row.dimmed {
  opacity: 0.4;
}

.row.dimmed:hover,
.row.dimmed.selected,
.row.dimmed.focused {
  opacity: 1;
}

.row.dir .name-text {
  font-weight: 500;
}

.row.missing .name-text {
  color: var(--fg-faint);
  text-decoration: line-through;
  text-decoration-thickness: 1px;
}

.cell {
  min-width: 0;
  overflow: hidden;
}

.name {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
}

.glyph {
  flex: none;
  font-size: var(--fs-md);
  opacity: 0.85;
}

.name-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.size,
.versions {
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  text-align: right;
}

.versions {
  text-align: center;
}

.mtime {
  font-size: var(--fs-sm);
  color: var(--fg-muted);
  white-space: nowrap;
}

.tags {
  display: flex;
  align-items: center;
  gap: var(--sp-1);
  overflow: hidden;
}

.status {
  display: flex;
  justify-content: flex-start;
}
</style>
