<script setup lang="ts">
/**
 * Single dispatch point for every dialog.
 *
 * `stores/ui.modal` says which one is open and `dialogState` carries its
 * payload. Every `ModalKind` except `none` has a real branch below, so no
 * dialog can open onto a blank surface.
 *
 * Esc is handled inside each dialog shell, which keeps "Esc closes the topmost
 * surface" unambiguous when one dialog opens another (relation -> picker).
 */

import { computed, ref } from 'vue'
import * as api from '@/api/client'
import { readVersionDeleteRefs } from '@/api/client'
import type { Relation, InlineRef } from '@/api/types'
import { useUi } from '@/stores/ui'
import { refresh } from '@/stores/browser'
import { useAssetDetail } from '@/stores/asset'
import { closeTab } from '@/stores/tabs'
import { closeCurrentProject } from '@/stores/project'
import { reportError, toastOk } from '@/stores/toast'
import { closeDialog, readDialog, type DialogPayloads } from './dialogState'
import ConfirmDialog from './dialogs/ConfirmDialog.vue'
import PromptDialog from './dialogs/PromptDialog.vue'
import MoveDialog from './dialogs/MoveDialog.vue'
import ImportConflictDialog from './dialogs/ImportConflictDialog.vue'
import RestoreDialog from './dialogs/RestoreDialog.vue'
import EditConflictDialog from './dialogs/EditConflictDialog.vue'
import RelationDialog from './dialogs/RelationDialog.vue'
import TargetPickerDialog from './dialogs/TargetPickerDialog.vue'
import RebindDialog from './dialogs/RebindDialog.vue'
import SettingsDialog from './dialogs/SettingsDialog.vue'
import IntegrityDialog from './dialogs/IntegrityDialog.vue'
import ShortcutsDialog from './dialogs/ShortcutsDialog.vue'
import TagEditDialog from './dialogs/TagEditDialog.vue'
import TemplateFillDialog from './dialogs/TemplateFillDialog.vue'
import { tagList } from '@/stores/tags'
import zhCN from '@/locales/zh-CN'

const { modal } = useUi()
const { loadAsset, reloadCurrent } = useAssetDetail()

const busy = ref(false)
const errorText = ref<string | null>(null)
/** Existing tag names, so the dialog can warn before a duplicate rename. */
const allTagNames = computed(() => tagList.value.map((tag) => tag.name))
/** Set when the API refuses to delete a referenced version (409). */
const blockedRefs = ref<{ relations: Relation[]; inlineRefs: InlineRef[] } | null>(null)

function payload<K extends keyof DialogPayloads>(kind: K): DialogPayloads[K] | null {
  return readDialog(kind)
}

function close(): void {
  errorText.value = null
  busy.value = false
  blockedRefs.value = null
  closeDialog()
}

async function run(action: () => Promise<void>): Promise<void> {
  busy.value = true
  errorText.value = null
  try {
    await action()
    close()
  } catch (cause) {
    errorText.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    busy.value = false
  }
}

const deleteNames = computed(() => payload('delete')?.names ?? [])
const restoreDirty = computed(() => payload('restore')?.dirty ?? false)

/* ---------------- fs: new-folder / rename / move / delete ---------------- */

async function submitNewFolder(value: string): Promise<void> {
  await run(async () => {
    const data = payload('new-folder')
    if (!data) return
    await api.makeDir(data.dir ? `${data.dir}/${value}` : value)
    toastOk(zhCN.toast.saved)
    await refresh()
  })
}

async function submitRename(value: string): Promise<void> {
  await run(async () => {
    const data = payload('rename')
    if (!data) return
    await api.renamePath(data.path, value)
    toastOk(zhCN.toast.renamed)
    await refresh()
    if (data.assetId) await loadAsset(data.assetId)
  })
}

async function submitMove(value: string): Promise<void> {
  await run(async () => {
    const data = payload('move')
    if (!data) return
    for (const path of data.paths) await api.movePath(path, value)
    toastOk(zhCN.toast.moved)
    await refresh()
  })
}

async function confirmDelete(): Promise<void> {
  await run(async () => {
    const data = payload('delete')
    if (!data) return
    await api.deletePaths(data.paths, true)
    toastOk(zhCN.toast.deleted)
    await refresh()
  })
}

/* ---------------- versions ---------------- */

async function submitSaveVersion(input: { value: string; note: string }): Promise<void> {
  await run(async () => {
    const data = payload('save-version')
    if (!data) return
    const version = await api.saveNewVersion(data.assetId, {
      displayName: input.value || undefined,
      note: input.note || undefined,
    })
    toastOk(zhCN.dialog.saveVersionSuccess.replace('{name}', version?.displayName ?? ''))
    await loadAsset(data.assetId)
    await refresh()
  })
}

async function submitVersionEdit(input: { value: string; note: string }): Promise<void> {
  await run(async () => {
    const data = payload('version-edit')
    if (!data) return
    await api.updateVersion(data.version.id, {
      displayName: input.value || undefined,
      note: input.note || undefined,
    })
    toastOk(zhCN.toast.saved)
    await reloadCurrent()
  })
}

/** A referenced version cannot be deleted: show its refs instead of deleting. */
async function confirmVersionDelete(): Promise<void> {
  const data = payload('version-delete')
  if (!data) return
  busy.value = true
  errorText.value = null
  blockedRefs.value = null
  try {
    await api.deleteVersion(data.version.id)
    toastOk(zhCN.toast.versionDeleted)
    await reloadCurrent()
    await refresh()
    close()
  } catch (cause) {
    const refs = readVersionDeleteRefs(cause)
    if (refs) {
      blockedRefs.value = refs
      return
    }
    errorText.value = cause instanceof Error ? cause.message : zhCN.error.toastTitle
    reportError(cause)
  } finally {
    busy.value = false
  }
}

/* ---------------- tabs / project ---------------- */

function discardAndClose(): void {
  const data = payload('unsaved')
  if (!data) return
  closeTab(data.tabId)
  toastOk(zhCN.toast.unsavedClosedHint)
  close()
}

async function confirmCloseProject(): Promise<void> {
  await run(async () => {
    await closeCurrentProject()
  })
}
</script>

<template>
  <!-- 1. new-folder -->
  <PromptDialog
    v-if="modal === 'new-folder'"
    :title="zhCN.dialog.newFolderTitle"
    :label="zhCN.dialog.newFolderLabel"
    :placeholder="zhCN.dialog.newFolderPlaceholder"
    :busy="busy"
    :error-text="errorText"
    @submit="submitNewFolder($event.value)"
    @close="close"
  />

  <!-- 2. rename -->
  <PromptDialog
    v-else-if="modal === 'rename'"
    :title="zhCN.dialog.renameTitle"
    :label="zhCN.dialog.renameLabel"
    :initial="payload('rename')?.name ?? ''"
    :busy="busy"
    :error-text="errorText"
    @submit="submitRename($event.value)"
    @close="close"
  />

  <!-- 3. move -->
  <MoveDialog
    v-else-if="modal === 'move'"
    :paths="payload('move')?.paths ?? []"
    :from-dir="payload('move')?.fromDir ?? ''"
    :busy="busy"
    :error-text="errorText"
    @submit="submitMove"
    @close="close"
  />

  <!-- 4. delete -->
  <ConfirmDialog
    v-else-if="modal === 'delete'"
    :title="zhCN.dialog.deleteTitle"
    :body="`${zhCN.dialog.deleteBody.replace('{n}', String(deleteNames.length))}\n${deleteNames.join('\n')}`"
    :confirm-label="zhCN.dialog.deleteTrash"
    danger
    :busy="busy"
    @confirm="confirmDelete"
    @close="close"
  />

  <!-- 5. import: the picker lives in the browser toolbar; this explains it -->
  <ConfirmDialog
    v-else-if="modal === 'import'"
    :title="zhCN.dialog.importTitle"
    :body="zhCN.dialog.importDropHint"
    :confirm-label="zhCN.app.close"
    @confirm="close"
    @close="close"
  />

  <!-- 6. import-conflict -->
  <ImportConflictDialog
    v-else-if="modal === 'import-conflict' && payload('import-conflict')"
    :dir="payload('import-conflict')?.dir ?? ''"
    :files="payload('import-conflict')?.files ?? []"
    :conflict="payload('import-conflict')?.conflict ?? []"
    @close="close"
  />

  <!-- 7. save-version -->
  <PromptDialog
    v-else-if="modal === 'save-version'"
    :title="zhCN.dialog.saveVersionTitle"
    :label="zhCN.dialog.saveVersionName"
    :placeholder="zhCN.dialog.saveVersionNamePlaceholder"
    :initial="payload('save-version')?.suggestName ?? ''"
    :confirm-label="zhCN.dialog.saveVersionSubmit"
    :note-label="zhCN.dialog.saveVersionNote"
    :note-placeholder="zhCN.dialog.saveVersionNotePlaceholder"
    :required="false"
    :busy="busy"
    :error-text="errorText"
    @submit="submitSaveVersion"
    @close="close"
  />

  <!-- 8. restore -->
  <RestoreDialog
    v-else-if="modal === 'restore' && payload('restore')"
    :asset-id="payload('restore')?.assetId ?? ''"
    :version-id="payload('restore')?.versionId ?? ''"
    :version-name="payload('restore')?.versionName ?? ''"
    :dirty="restoreDirty"
    @close="close"
    @done="close"
  />

  <!-- 9. version-edit -->
  <PromptDialog
    v-else-if="modal === 'version-edit' && payload('version-edit')"
    :title="zhCN.dialog.versionEditTitle"
    :label="zhCN.dialog.versionName"
    :initial="payload('version-edit')?.version.displayName ?? ''"
    :note-label="zhCN.dialog.versionNote"
    :initial-note="payload('version-edit')?.version.note ?? ''"
    :required="false"
    :busy="busy"
    :error-text="errorText"
    @submit="submitVersionEdit"
    @close="close"
  />

  <!-- template-fill: fill a Markdown template and copy the result -->
  <TemplateFillDialog
    v-else-if="modal === 'template-fill' && payload('template-fill')"
    :key="payload('template-fill')?.assetId ?? 'tpl'"
    :asset-id="payload('template-fill')!.assetId"
    :rel-path="payload('template-fill')!.relPath"
    :name="payload('template-fill')!.name"
    @close="close"
  />

  <!-- tag-settings: colour / rename / delete for one tag -->
  <TagEditDialog
    v-else-if="modal === 'tag-settings' && payload('tag-settings')"
    :key="payload('tag-settings')?.tag.id ?? 'tag'"
    :tag="payload('tag-settings')!.tag"
    :existing-names="allTagNames"
    @done="close"
    @close="close"
  />

  <!-- 10. version-delete -->
  <ConfirmDialog
    v-else-if="modal === 'version-delete'"
    :title="zhCN.dialog.versionDeleteTitle"
    :body="zhCN.dialog.versionDeleteBody.replace('{name}', payload('version-delete')?.version.displayName ?? '')"
    :confirm-label="zhCN.app.delete"
    danger
    :busy="busy"
    @confirm="confirmVersionDelete"
    @close="close"
  >
    <div v-if="blockedRefs" class="blocked">
      <strong class="blocked-title">{{ zhCN.dialog.versionDeleteBlocked }}</strong>
      <p class="hint">{{ zhCN.dialog.versionDeleteBlockedHint }}</p>

      <p v-if="blockedRefs.relations.length > 0" class="blocked-group">
        {{ zhCN.dialog.versionDeleteRefsRelations }}
      </p>
      <ul v-if="blockedRefs.relations.length > 0" class="refs">
        <li v-for="relation in blockedRefs.relations" :key="relation.id" class="ref truncate">
          {{ relation.source.assetName }} → {{ relation.target.assetName }}
        </li>
      </ul>

      <p v-if="blockedRefs.inlineRefs.length > 0" class="blocked-group">
        {{ zhCN.dialog.versionDeleteRefsInline }}
      </p>
      <ul v-if="blockedRefs.inlineRefs.length > 0" class="refs">
        <li v-for="ref in blockedRefs.inlineRefs" :key="ref.id" class="ref truncate">
          {{ ref.source.assetName }} → {{ ref.target.assetName }}
        </li>
      </ul>
    </div>
    <p v-else-if="errorText" class="error">{{ errorText }}</p>
  </ConfirmDialog>

  <!-- 11. relation -->
  <RelationDialog
    v-else-if="modal === 'relation' && payload('relation')"
    :key="`relation-${JSON.stringify(payload('relation'))}`"
    :draft="payload('relation') as NonNullable<ReturnType<typeof payload<'relation'>>>"
    @close="close"
    @done="close"
  />

  <!-- 12. target-picker -->
  <TargetPickerDialog
    v-else-if="modal === 'target-picker' && payload('target-picker')"
    :payload="payload('target-picker') as NonNullable<ReturnType<typeof payload<'target-picker'>>>"
  />

  <!-- 13. rebind -->
  <RebindDialog
    v-else-if="modal === 'rebind' && payload('rebind')"
    :asset-id="payload('rebind')?.assetId ?? ''"
    :name="payload('rebind')?.name ?? ''"
    :candidates="payload('rebind')?.candidates ?? []"
    @close="close"
  />

  <!-- 14. edit-conflict -->
  <EditConflictDialog
    v-else-if="modal === 'edit-conflict' && payload('edit-conflict')"
    :name="payload('edit-conflict')?.name ?? ''"
    :rel-path="payload('edit-conflict')?.relPath ?? ''"
    :my-content="payload('edit-conflict')?.myContent ?? ''"
    :their-content="payload('edit-conflict')?.theirContent ?? ''"
    @resolve="
      (result: { action: 'reload' | 'overwrite' | 'save-as'; copyPath?: string }) => {
        const data = payload('edit-conflict')
        close()
        if (data) void data.resolve(result.action, result.copyPath)
      }
    "
    @close="close"
  />

  <!-- 15. unsaved -->
  <ConfirmDialog
    v-else-if="modal === 'unsaved'"
    :title="zhCN.dialog.unsavedTitle"
    :body="zhCN.dialog.unsavedBody.replace('{name}', payload('unsaved')?.name ?? '')"
    :confirm-label="zhCN.dialog.unsavedDiscard"
    danger
    @confirm="discardAndClose"
    @close="close"
  />

  <!-- 16. settings -->
  <SettingsDialog v-else-if="modal === 'settings'" @close="close" />

  <!-- 17. integrity -->
  <IntegrityDialog
    v-else-if="modal === 'integrity'"
    :report="payload('integrity')?.report ?? null"
    @close="close"
  />

  <!-- 18. close-project -->
  <ConfirmDialog
    v-else-if="modal === 'close-project'"
    :title="zhCN.dialog.closeConfirmTitle"
    :body="zhCN.dialog.closeConfirmBody"
    :confirm-label="zhCN.app.confirm"
    danger
    :busy="busy"
    @confirm="confirmCloseProject"
    @close="close"
  />

  <!-- 19. shortcuts -->
  <ShortcutsDialog v-else-if="modal === 'shortcuts'" @close="close" />
</template>

<style scoped>
.blocked {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  padding: var(--sp-3);
  border-radius: var(--r-md);
  border: 1px solid var(--danger);
  background: var(--danger-soft);
}

.blocked-title {
  font-size: var(--fs-sm);
  color: var(--danger);
}

.blocked-group {
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  font-weight: 600;
  margin-top: var(--sp-1);
}

.refs {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.ref {
  font-size: var(--fs-xs);
  color: var(--fg);
  padding: 2px var(--sp-2);
  border-radius: var(--r-sm);
  background: var(--bg-panel-2);
}

.error {
  font-size: var(--fs-sm);
  color: var(--danger);
}
</style>
