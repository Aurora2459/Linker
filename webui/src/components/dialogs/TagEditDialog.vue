<script setup lang="ts">
/**
 * Tag settings: rename, recolour, or delete one tag (API.md §7).
 *
 * Colour is a display property only — it never changes what the tag matches —
 * and the delete path is a second, explicit confirmation because it removes the
 * tag from every file in the project.
 */

import { computed, ref } from 'vue'
import type { Tag } from '@/api/types'
import { deleteTag, tagChipStyleForColor, updateTag } from '@/stores/tags'
import { refresh } from '@/stores/browser'
import { reloadCurrent } from '@/stores/asset'
import { toastOk } from '@/stores/toast'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  tag: Tag
  /** Tag names already in the catalogue, for the duplicate check on rename. */
  existingNames: string[]
}>()

/** `done` carries the new name after a rename so callers can fix stale filters. */
const emit = defineEmits<{ close: []; done: [newName: string | null] }>()

/** Preset swatches; "none" is a separate reset button rendered before them. */
const PRESET_COLORS = [
  '#e5676b',
  '#e0894a',
  '#e0a33e',
  '#4fbf7f',
  '#3aa8a0',
  '#5b9dff',
  '#8a7cf0',
  '#c76bb0',
  '#8d939c',
]

const HEX_PATTERN = /^#[0-9a-fA-F]{6}$/

const name = ref(props.tag.name)
const color = ref<string | null>(props.tag.color ?? null)
const customHex = ref(props.tag.color ?? '')
const busy = ref(false)
/** Deleting needs a second click on an explicit confirm button. */
const confirmingDelete = ref(false)

const trimmedName = computed(() => name.value.trim())

const nameError = computed<string | null>(() => {
  if (!trimmedName.value) return zhCN.dialog.tagNameRequired
  const taken = props.existingNames.some(
    (item) => item.toLowerCase() === trimmedName.value.toLowerCase() && item !== props.tag.name,
  )
  return taken ? zhCN.dialog.tagRenameConflict : null
})

const dirty = computed(
  () => trimmedName.value !== props.tag.name || (color.value ?? null) !== (props.tag.color ?? null),
)

const colorInvalid = computed(() => color.value !== null && !HEX_PATTERN.test(color.value))

const canSave = computed(() => !busy.value && !nameError.value && dirty.value && !colorInvalid.value)

function pickPreset(value: string | null): void {
  color.value = value
  customHex.value = value ?? ''
}

function onCustomInput(): void {
  const raw = customHex.value.trim()
  if (!raw) {
    color.value = null
    return
  }
  const withHash = raw.startsWith('#') ? raw : `#${raw}`
  color.value = withHash
  if (HEX_PATTERN.test(withHash)) customHex.value = withHash
}

async function save(): Promise<void> {
  if (!canSave.value) return
  busy.value = true
  // Only send what changed: PATCH leaves omitted fields untouched.
  const body: { name?: string; color?: string | null } = {}
  if (trimmedName.value !== props.tag.name) body.name = trimmedName.value
  if ((color.value ?? null) !== (props.tag.color ?? null)) body.color = color.value
  // The store funnels its own failures through reportError.
  const updated = await updateTag(props.tag.id, body)
  busy.value = false
  if (!updated) return
  toastOk(zhCN.dialog.tagEditSaved)
  // The detail panel keeps the old name in its own copy, so reload it too.
  await refresh()
  await reloadCurrent()
  emit('done', trimmedName.value)
  emit('close')
}

async function remove(): Promise<void> {
  if (busy.value) return
  busy.value = true
  const ok = await deleteTag(props.tag.id)
  busy.value = false
  if (!ok) return
  toastOk(zhCN.dialog.tagDeleteDone)
  await refresh()
  await reloadCurrent()
  emit('done', null)
  emit('close')
}
</script>

<template>
  <DialogShell
    :title="zhCN.dialog.tagEditTitle"
    :subtitle="zhCN.dialog.tagEditSubtitle"
    :width="460"
    @close="emit('close')"
  >
    <label class="field">
      <span class="field-label">{{ zhCN.dialog.tagNameLabel }}</span>
      <input
        v-model="name"
        type="text"
        :placeholder="zhCN.dialog.tagNamePlaceholder"
        :disabled="busy"
        autocomplete="off"
      />
      <span v-if="nameError" class="field-error">{{ nameError }}</span>
    </label>

    <div class="field">
      <span class="field-label">{{ zhCN.dialog.tagColorLabel }}</span>
      <div class="swatches">
        <button
          type="button"
          class="swatch is-none"
          :class="{ active: color === null }"
          :title="zhCN.dialog.tagColorNone"
          :disabled="busy"
          @click="pickPreset(null)"
        >
          <span class="slash" />
        </button>
        <button
          v-for="preset in PRESET_COLORS"
          :key="preset"
          type="button"
          class="swatch"
          :class="{ active: color?.toLowerCase() === preset.toLowerCase() }"
          :style="{ background: preset }"
          :title="preset"
          :disabled="busy"
          @click="pickPreset(preset)"
        />
      </div>

      <label class="custom">
        <span class="field-label">{{ zhCN.dialog.tagColorCustom }}</span>
        <input
          v-model="customHex"
          type="text"
          class="mono"
          :placeholder="zhCN.dialog.tagColorCustomPlaceholder"
          :disabled="busy"
          autocomplete="off"
          @input="onCustomInput"
        />
      </label>
      <span v-if="colorInvalid" class="field-error">{{ zhCN.dialog.tagColorInvalid }}</span>

      <div class="preview">
        <span
          class="chip"
          :style="tagChipStyleForColor(color) ?? undefined"
        >
          {{ trimmedName || props.tag.name }}
        </span>
      </div>
    </div>

    <section class="danger-zone">
      <span class="field-label">{{ zhCN.dialog.tagDelete }}</span>
      <p class="field-hint">{{ zhCN.dialog.tagDeleteHint }}</p>
      <button
        v-if="!confirmingDelete"
        class="btn is-sm is-danger"
        :disabled="busy"
        @click="confirmingDelete = true"
      >
        {{ zhCN.dialog.tagDelete }}
      </button>
      <div v-else class="confirm-row">
        <button class="btn is-sm is-danger" :disabled="busy" @click="remove">
          <span v-if="busy" class="spinner" />
          {{ zhCN.dialog.tagDeleteConfirmLabel }}
        </button>
        <button class="btn is-sm is-ghost" :disabled="busy" @click="confirmingDelete = false">
          {{ zhCN.app.cancel }}
        </button>
      </div>
    </section>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">
        {{ zhCN.app.cancel }}
      </button>
      <button class="btn is-primary" :disabled="!canSave" @click="save">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.tagEditSave }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.field {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.field-label {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.field-hint {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.field-error {
  font-size: var(--fs-xs);
  color: var(--danger);
}

.swatches {
  display: flex;
  flex-wrap: wrap;
  gap: var(--sp-2);
}

.swatch {
  position: relative;
  width: 26px;
  height: 26px;
  border-radius: var(--r-pill);
  border: 1px solid var(--border-strong);
}

.swatch.active {
  box-shadow: 0 0 0 2px var(--bg-panel), 0 0 0 4px var(--accent);
}

.swatch.is-none {
  background: var(--bg-badge);
  overflow: hidden;
}

.swatch.is-none .slash {
  position: absolute;
  inset: 50% 2px auto;
  height: 1px;
  background: var(--danger);
  transform: rotate(-45deg);
  transform-origin: center;
}

.custom {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.preview {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.danger-zone {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border: 1px solid var(--border-subtle);
  border-radius: var(--r-md);
}

.confirm-row {
  display: flex;
  gap: var(--sp-2);
}
</style>