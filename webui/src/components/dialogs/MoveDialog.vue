<script setup lang="ts">
/**
 * "Move to" destination picker.
 *
 * The normal path is browsing: FolderPicker walks one directory level at a
 * time and every navigation publishes the target through `update:modelValue`.
 * Pasting a path stays available behind the advanced disclosure, because some
 * users know the exact destination already.
 *
 * This component never performs the move. It emits the chosen target and the
 * caller runs `api.movePath`, so a 409 name conflict surfaces exactly as the
 * server reported it instead of being reinterpreted here.
 */

import { computed, ref } from 'vue'
import { normalizeRelPath } from '@/utils/path'
import DialogShell from './DialogShell.vue'
import FolderPicker from '../FolderPicker.vue'
import zhCN from '@/locales/zh-CN'

const props = withDefaults(
  defineProps<{
    paths: string[]
    /** Directory the items come from; moving onto itself is a no-op. */
    fromDir: string
    busy?: boolean
    errorText?: string | null
  }>(),
  { busy: false, errorText: null },
)

const emit = defineEmits<{
  submit: [target: string]
  close: []
}>()

const target = ref(normalizeRelPath(props.fromDir))
const advanced = ref(false)
const manual = ref(target.value)

const source = computed(() => normalizeRelPath(props.fromDir))

/** A `..` segment would escape the project root, which the API rejects. */
const manualPathInvalid = computed(() =>
  manual.value
    .replace(/\\/g, '/')
    .split('/')
    .some((segment) => segment === '..'),
)

/** The advanced field wins while it is open, so confirm must judge that value. */
const effective = computed(() =>
  normalizeRelPath(advanced.value ? manual.value : target.value),
)

const sameDir = computed(() => effective.value === source.value)

/**
 * An empty target is the project root, which is a real destination — the old
 * prompt documented it as "leave blank for the project root". Disabling it here
 * would make the root unreachable from the picker, so only same-directory and
 * `..` paths are refused.
 */
const canConfirm = computed(
  () => !props.busy && !sameDir.value && !manualPathInvalid.value,
)

const subtitle = computed(() => zhCN.dialog.moveBody.replace('{n}', String(props.paths.length)))

function onPick(value: string): void {
  target.value = value
  if (!advanced.value) manual.value = value
}

function toggleAdvanced(): void {
  advanced.value = !advanced.value
  if (advanced.value) manual.value = target.value
}

function submit(): void {
  if (!canConfirm.value) return
  emit('submit', effective.value)
}
</script>

<template>
  <DialogShell :title="zhCN.dialog.moveTitle" :subtitle="subtitle" :width="520" @close="emit('close')">
    <p class="dest">
      <span class="dest-label">{{ zhCN.dialog.moveLabel }}</span>
      <span class="dest-path mono truncate">{{ effective || zhCN.tree.root }}</span>
    </p>

    <FolderPicker :model-value="target" @update:model-value="onPick" />

    <p v-if="sameDir" class="warn">{{ zhCN.dialog.moveSameDir }}</p>

    <div class="advanced">
      <button class="btn is-ghost is-sm" @click="toggleAdvanced">
        {{ advanced ? '▾' : '▸' }} {{ zhCN.dialog.moveAdvanced }}
      </button>

      <template v-if="advanced">
        <div class="field">
          <input
            v-model="manual"
            :placeholder="zhCN.dialog.movePlaceholder"
            autocomplete="off"
            spellcheck="false"
            @keydown.enter.prevent="submit"
          />
        </div>
        <p v-if="manualPathInvalid" class="error">{{ zhCN.dialog.moveManualInvalid }}</p>
        <p v-else class="hint">{{ zhCN.dialog.moveHint }}</p>
      </template>
    </div>

    <p v-if="errorText" class="error">{{ errorText }}</p>

    <template #footer>
      <button class="btn is-ghost" :disabled="busy" @click="emit('close')">
        {{ zhCN.app.cancel }}
      </button>
      <button class="btn is-primary" :disabled="!canConfirm" @click="submit">
        <span v-if="busy" class="spinner" />
        {{ zhCN.dialog.moveSubmit }}
      </button>
    </template>
  </DialogShell>
</template>

<style scoped>
.dest {
  display: flex;
  align-items: baseline;
  gap: var(--sp-2);
  min-width: 0;
}

.dest-label {
  flex: none;
  font-size: var(--fs-sm);
  font-weight: 600;
  color: var(--fg-muted);
}

.dest-path {
  flex: 1;
  min-width: 0;
  font-size: var(--fs-sm);
  color: var(--fg-strong);
}

.advanced {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  align-items: flex-start;
}

.warn {
  font-size: var(--fs-sm);
  color: var(--warn);
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
