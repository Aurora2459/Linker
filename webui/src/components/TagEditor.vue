<script setup lang="ts">
/**
 * Tag chips plus an inline typeahead. `suggestTags` matches the catalogue that
 * `stores/tags` already keeps warm, so adding an existing tag needs no request.
 */

import { computed, ref, useTemplateRef } from 'vue'
import type { Tag } from '@/api/types'
import { createTag, hasTag, suggestTags, tagChipStyle } from '@/stores/tags'
import { setTags } from '@/stores/asset'
import { reportError, toastOk } from '@/stores/toast'
import { openDialog } from './dialogState'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  tags: Tag[]
  disabled: boolean
}>()

const emit = defineEmits<{ changed: [] }>()

const query = ref('')
const editing = ref(false)
const busy = ref(false)
const input = useTemplateRef<HTMLInputElement>('input')

const suggestions = computed<Tag[]>(() => {
  const existing = new Set(props.tags.map((tag) => tag.name))
  return suggestTags(query.value, 8).filter((tag) => !existing.has(tag.name))
})

const trimmed = computed(() => query.value.trim())
const canCreate = computed(() => trimmed.value.length > 0 && !hasTag(trimmed.value))

function openEditor(): void {
  editing.value = true
  query.value = ''
  requestAnimationFrame(() => input.value?.focus())
}

async function commit(names: string[]): Promise<void> {
  if (props.disabled || busy.value) return
  busy.value = true
  try {
    const next = [...new Set([...props.tags.map((tag) => tag.name), ...names])]
    const ok = await setTags(next)
    if (ok) {
      toastOk(zhCN.toast.tagAdded)
      emit('changed')
      query.value = ''
      editing.value = false
    }
  } catch (cause) {
    reportError(cause)
  } finally {
    busy.value = false
  }
}

async function addTyped(): Promise<void> {
  const name = trimmed.value
  if (!name) return
  // A brand-new tag opens the colour dialog first: picking a colour at creation
  // time is the natural moment for it, and otherwise the only way to colour a
  // tag was to find the "⋯" item in the toolbar popover afterwards.
  if (!hasTag(name)) {
    const created = await createTag(name)
    if (created) {
      // `tag-settings` is a global modal, so the dialog survives this component
      // being re-rendered by the commit below.
      openDialog('tag-settings', { tag: created })
    }
    await commit([name])
    return
  }
  await commit([name])
}

async function remove(tag: Tag): Promise<void> {
  if (props.disabled || busy.value) return
  busy.value = true
  try {
    const next = props.tags.map((item) => item.name).filter((name) => name !== tag.name)
    const ok = await setTags(next)
    if (ok) {
      toastOk(zhCN.toast.tagRemoved)
      emit('changed')
    }
  } catch (cause) {
    reportError(cause)
  } finally {
    busy.value = false
  }
}

function cancel(): void {
  editing.value = false
  query.value = ''
}
</script>

<template>
  <div class="tags">
    <div class="chips">
      <span
        v-for="tag in tags"
        :key="tag.id"
        class="chip tag-chip"
        :style="tagChipStyle(tag.name)"
      >
        {{ tag.name }}
        <button
          v-if="!disabled"
          class="chip-x"
          :title="zhCN.dialog.tagRemove"
          :disabled="busy"
          @click="remove(tag)"
        >
          ✕
        </button>
      </span>

      <span v-if="tags.length === 0 && !editing" class="hint">{{ zhCN.detail.tagEmpty }}</span>

      <button v-if="!editing && !disabled" class="add" :title="zhCN.dialog.tagAdd" @click="openEditor">
        +
      </button>
    </div>

    <div v-if="editing" class="editor">
      <input
        ref="input"
        v-model="query"
        :placeholder="zhCN.dialog.tagPlaceholder"
        :disabled="busy"
        autocomplete="off"
        @keydown.enter.prevent="addTyped"
        @keydown.esc.prevent="cancel"
      />

      <div v-if="suggestions.length > 0 || canCreate" class="suggest">
        <button
          v-for="tag in suggestions"
          :key="tag.id"
          class="suggest-item"
          @click="commit([tag.name])"
        >
          {{ tag.name }}
          <span v-if="tag.count" class="muted mono">{{ tag.count }}</span>
        </button>
        <button v-if="canCreate" class="suggest-item create" @click="addTyped">
          + {{ zhCN.dialog.tagAdd }}「{{ trimmed }}」
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.tags {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.chips {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-2);
}

/* Unchanged by default: a coloured chip gets its tint, border and text colour
   from `tagChipStyle`, an uncoloured one keeps the plain theme chip. */
.tag-chip {
  padding-right: var(--sp-1);
  height: 22px;
}

.chip-x {
  width: 14px;
  height: 14px;
  border-radius: var(--r-sm);
  color: var(--fg-faint);
  font-size: 9px;
  line-height: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.chip-x:hover:not(:disabled) {
  background: var(--bg-active);
  color: var(--danger);
}

.add {
  width: 22px;
  height: 22px;
  border-radius: var(--r-pill);
  border: 1px dashed var(--border-strong);
  color: var(--fg-muted);
  font-size: var(--fs-sm);
  line-height: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.add:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.editor {
  position: relative;
}

.editor input {
  width: 100%;
  height: 26px;
}

.suggest {
  position: absolute;
  top: calc(100% + 2px);
  left: 0;
  right: 0;
  z-index: var(--z-dropdown);
  max-height: 200px;
  overflow: auto;
  padding: var(--sp-2);
  background: var(--bg-raised);
  border: 1px solid var(--border-strong);
  border-radius: var(--r-md);
  box-shadow: var(--shadow-md);
  display: flex;
  flex-direction: column;
}

.suggest-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  text-align: left;
  font-size: var(--fs-md);
  color: var(--fg);
}

.suggest-item:hover {
  background: var(--bg-hover);
}

.suggest-item.create {
  color: var(--accent);
}

.muted {
  color: var(--fg-faint);
  font-size: var(--fs-xs);
}
</style>
