<script setup lang="ts">
/**
 * Create / edit a manual relation (API.md §6).
 *
 * Direction is explicit: `out` means current object -> target, `in` means
 * target -> current object. The target may be the file itself or one specific
 * version, which is what makes fixed-version references possible.
 */

import { computed, ref } from 'vue'
import * as api from '@/api/client'
import type { RelationDraft } from '../dialogState'
import { openDialog, relationDraft } from '../dialogState'
import { pickTarget, refreshDirectory } from '../actions'
import { reportError, toastOk } from '@/stores/toast'
import { reloadCurrent } from '@/stores/asset'
import DialogShell from './DialogShell.vue'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ draft: RelationDraft }>()
const emit = defineEmits<{ close: []; done: [] }>()

const label = ref(props.draft.label)
const description = ref(props.draft.description)
const direction = ref<'out' | 'in'>(props.draft.direction)
const target = ref(props.draft.target)
const busy = ref(false)
const errorText = ref<string | null>(null)

const isEdit = computed(() => props.draft.mode === 'edit')
const canSubmit = computed(() => !!target.value)

/**
 * Opens the picker, then reopens this dialog with the chosen target.
 *
 * Opening the picker swaps the single active modal, which *unmounts* this
 * component — so mutating `target.value` from the picker callback would write
 * to a dead instance and the relation would save with no target at all. The
 * draft is carried through `relationDraft` and the dialog is re-opened from
 * scratch with the picked target already attached.
 */
function chooseTarget(): void {
  const carried: RelationDraft = {
    ...props.draft,
    label: label.value,
    description: description.value,
    direction: direction.value,
    target: target.value,
  }
  relationDraft.value = carried
  pickTarget(
    (picked) => {
      relationDraft.value = null
      openDialog('relation', { ...carried, target: picked })
    },
    { allowVersion: true, returnDraft: carried },
  )
}

async function submit(): Promise<void> {
  const picked = target.value
  if (!picked) return
  busy.value = true
  errorText.value = null
  try {
    if (isEdit.value && props.draft.relationId) {
      await api.updateRelation(props.draft.relationId, {
        label: label.value.trim() || null,
        description: description.value.trim() || null,
        target: { assetId: picked.assetId, versionId: picked.versionId },
      })
    } else {
      const current = { assetId: props.draft.assetId, versionId: props.draft.versionId }
      const other = { assetId: picked.assetId, versionId: picked.versionId }
      await api.createRelation({
        source: direction.value === 'out' ? current : other,
        target: direction.value === 'out' ? other : current,
        label: label.value.trim() || null,
        description: description.value.trim() || null,
      })
    }
    toastOk(zhCN.dialog.relationSaved)
    await reloadCurrent()
    refreshDirectory()
    emit('done')
    emit('close')
  } catch (cause) {
    errorText.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    busy.value = false
  }
}
</script>

<template>
  <DialogShell
    :title="isEdit ? zhCN.dialog.relationEditTitle : zhCN.dialog.relationAddTitle"
    :width="520"
    @close="emit('close')"
  >
    <div v-if="!isEdit" class="field">
      <label>{{ zhCN.dialog.relationDirection }}</label>
      <div class="segmented">
        <button
          class="seg"
          :class="{ active: direction === 'out' }"
          @click="direction = 'out'"
        >
          {{ zhCN.dialog.relationOut }}
        </button>
        <button class="seg" :class="{ active: direction === 'in' }" @click="direction = 'in'">
          {{ zhCN.dialog.relationIn }}
        </button>
      </div>
    </div>

    <div class="field">
      <label>{{ zhCN.dialog.relationTarget }}</label>
      <button class="picker" @click="chooseTarget">
        <template v-if="target">
          <span class="picker-name truncate">{{ target.name }}</span>
          <span v-if="target.versionId" class="badge tone-accent">
            {{ target.versionName ?? zhCN.dialog.relationTargetVersion }}
          </span>
          <span v-else class="badge tone-muted">{{ zhCN.dialog.relationTargetFile }}</span>
          <span class="picker-path truncate mono">{{ target.relPath }}</span>
        </template>
        <span v-else class="hint">{{ zhCN.dialog.relationPick }}</span>
      </button>
    </div>

    <div class="field">
      <label for="rel-label">{{ zhCN.dialog.relationLabel }}</label>
      <input
        id="rel-label"
        v-model="label"
        :placeholder="zhCN.dialog.relationLabelPlaceholder"
        autocomplete="off"
      />
    </div>

    <div class="field">
      <label for="rel-desc">{{ zhCN.dialog.relationDesc }}</label>
      <textarea
        id="rel-desc"
        v-model="description"
        :placeholder="zhCN.dialog.relationDescPlaceholder"
        rows="2"
      />
    </div>

    <p v-if="errorText" class="error">{{ errorText }}</p>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">
        {{ zhCN.app.cancel }}
      </button>
      <button class="btn is-primary" :disabled="busy || !canSubmit" @click="submit">
        <span v-if="busy" class="spinner" />
        {{ zhCN.app.save }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.segmented {
  display: flex;
  gap: 1px;
  padding: 2px;
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
}

.seg {
  flex: 1;
  padding: var(--sp-2) var(--sp-3);
  border-radius: var(--r-sm);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.seg.active {
  background: var(--bg-raised);
  color: var(--fg-strong);
  box-shadow: var(--shadow-sm);
}

.picker {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  width: 100%;
  padding: var(--sp-2) var(--sp-3);
  border: 1px solid var(--border);
  border-radius: var(--r-md);
  background: var(--bg-input);
  text-align: left;
  min-height: 32px;
}

.picker:hover {
  border-color: var(--accent);
}

.picker-name {
  font-size: var(--fs-md);
  color: var(--fg);
}

.picker-path {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  flex: 1;
  min-width: 0;
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
