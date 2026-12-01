<script setup lang="ts">
/**
 * One recursive tree row. Children render from the parent's lazy cache, so a
 * deep project expands without ever loading a directory twice.
 */

import type { Entry } from '@/api/types'
import { emptyNode, type NodeState } from './treeTypes'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  entry: Entry
  depth: number
  nodes: Record<string, NodeState>
  activePath: string
}>()

const emit = defineEmits<{
  toggle: [path: string]
  open: [entry: Entry]
}>()

function state(): NodeState {
  return props.nodes[props.entry.relPath] ?? emptyNode()
}

function onTwisty(event: MouseEvent): void {
  event.stopPropagation()
  emit('toggle', props.entry.relPath)
}
</script>

<template>
  <li class="node">
    <div
      class="row"
      :class="{ active: activePath === entry.relPath }"
      :style="{ paddingLeft: `${depth * 12 + 4}px` }"
      role="treeitem"
      :aria-expanded="state().expanded"
      @click="emit('open', entry)"
    >
      <button class="twisty" :title="state().expanded ? zhCN.app.collapse : zhCN.app.expand" @click="onTwisty">
        {{ state().expanded ? '▾' : '▸' }}
      </button>
      <span class="row-name truncate">{{ entry.name }}</span>
      <span v-if="state().loading" class="spinner" />
    </div>

    <ul v-if="state().expanded" class="list">
      <p v-if="state().error" class="node-error">{{ zhCN.tree.error }}</p>
      <p v-else-if="state().loaded && state().children.length === 0" class="node-empty">
        {{ zhCN.tree.empty }}
      </p>
      <TreeNodeRow
        v-for="child in state().children"
        :key="child.relPath"
        :entry="child"
        :depth="depth + 1"
        :nodes="nodes"
        :active-path="activePath"
        @toggle="(path: string) => emit('toggle', path)"
        @open="(child: Entry) => emit('open', child)"
      />
    </ul>
  </li>
</template>

<style scoped>
.node {
  list-style: none;
}

.list {
  list-style: none;
  margin: 0;
  padding: 0;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  height: 24px;
  padding-right: var(--sp-2);
  border-radius: var(--r-sm);
  cursor: pointer;
  color: var(--fg);
  font-size: var(--fs-md);
}

.row:hover {
  background: var(--bg-hover);
}

.row.active {
  background: var(--bg-selected);
  color: var(--fg-strong);
}

.row-name {
  flex: 1;
  min-width: 0;
}

.twisty {
  flex: none;
  width: 16px;
  text-align: center;
  color: var(--fg-faint);
  font-size: var(--fs-sm);
  line-height: 1;
}

.twisty:hover {
  color: var(--fg-strong);
}

.node-error,
.node-empty {
  padding: 2px var(--sp-2) 2px var(--sp-6);
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.node-error {
  color: var(--danger);
}
</style>
