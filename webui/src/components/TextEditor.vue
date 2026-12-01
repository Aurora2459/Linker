<script setup lang="ts">
/**
 * CodeMirror 6 editor for Markdown and plain text.
 *
 * The save path is deliberately explicit (docs/BEHAVIOR.md §5):
 *  - saving the working file and creating a version are separate operations
 *  - a 409 from the server surfaces as the `edit-conflict` dialog; nothing is
 *    overwritten without the user choosing so
 *  - a historical version opens read-only, so editing it is impossible
 *
 * Dirty state is reported upward so the tab can show its dot and the close
 * path can ask before discarding.
 */

import { onBeforeUnmount, onMounted, ref, watch, useTemplateRef } from 'vue'
import { EditorView, keymap, lineNumbers, highlightActiveLine, drawSelection } from '@codemirror/view'
import { EditorState, Compartment } from '@codemirror/state'
import { markdown } from '@codemirror/lang-markdown'
import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands'
import * as api from '@/api/client'
import { reportError, toastOk } from '@/stores/toast'
import { openDialog } from './dialogState'
import { buildReference } from '@/utils/linkerRef'
import { kindText } from './assetState'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  assetId: string
  relPath: string
  name: string
  kind: 'markdown' | 'text'
  /** Historical versions are view-only: no save path at all. */
  readOnly: boolean
}>()

const emit = defineEmits<{
  dirty: [dirty: boolean]
  saved: []
}>()

const host = useTemplateRef<HTMLDivElement>('host')
const loading = ref(true)
const saving = ref(false)
const dirty = ref(false)
const loadError = ref<string | null>(null)
const openedHash = ref('')
const stats = ref({ lines: 0, chars: 0 })

const editable = new Compartment()

let view: EditorView | null = null

function markDirty(next: boolean): void {
  if (dirty.value === next) return
  dirty.value = next
  emit('dirty', next)
}

function updateStats(text: string): void {
  stats.value = {
    lines: text ? text.split('\n').length : 0,
    chars: text.length,
  }
}

/** Editor theme bound to the CSS tokens so both themes stay readable. */
const editorTheme = EditorView.theme({
  '&': {
    height: '100%',
    backgroundColor: 'var(--bg-app)',
    color: 'var(--fg)',
    fontSize: 'var(--fs-md)',
  },
  '.cm-scroller': {
    fontFamily: 'var(--font-mono)',
    lineHeight: 'var(--lh-relaxed)',
    overflow: 'auto',
  },
  '.cm-content': { padding: 'var(--sp-5) 0' },
  '.cm-line': { padding: '0 var(--sp-6)' },
  '.cm-gutters': {
    backgroundColor: 'var(--bg-panel)',
    color: 'var(--fg-faint)',
    border: 'none',
    borderRight: '1px solid var(--border-subtle)',
  },
  '.cm-activeLine': { backgroundColor: 'var(--bg-hover)' },
  '.cm-activeLineGutter': { backgroundColor: 'var(--bg-hover)', color: 'var(--fg-muted)' },
  '&.cm-focused': { outline: 'none' },
  '.cm-selectionBackground, ::selection': { backgroundColor: 'var(--bg-selected) !important' },
  '.cm-cursor': { borderLeftColor: 'var(--accent)' },
})

function extensions(readOnly: boolean) {
  return [
    lineNumbers(),
    history(),
    drawSelection(),
    highlightActiveLine(),
    editorTheme,
    EditorView.lineWrapping,
    keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
    props.kind === 'markdown' ? markdown() : [],
    editable.of(EditorState.readOnly.of(readOnly)),
    EditorView.updateListener.of((update) => {
      if (!update.docChanged) return
      const text = update.state.doc.toString()
      updateStats(text)
      markDirty(true)
    }),
  ]
}

async function open(): Promise<void> {
  loading.value = true
  loadError.value = null
  try {
    const session = await api.openEditSession(props.assetId)
    openedHash.value = session.openedHash
    if (!host.value) return
    view?.destroy()
    view = new EditorView({
      state: EditorState.create({
        doc: session.content ?? '',
        extensions: extensions(props.readOnly),
      }),
      parent: host.value,
    })
    updateStats(session.content ?? '')
    markDirty(false)
  } catch (cause) {
    loadError.value = cause instanceof Error ? cause.message : zhCN.preview.loadFailed
    reportError(cause, zhCN.preview.loadFailed)
  } finally {
    loading.value = false
  }
}

/** Saves the buffer; a 409 hands the conflict to the shared dialog. */
async function save(force = false): Promise<void> {
  if (!view || props.readOnly || saving.value) return
  saving.value = true
  const content = view.state.doc.toString()
  try {
    await api.saveEdit(props.assetId, {
      content,
      openedHash: openedHash.value,
      clientId: clientId(),
      force,
    })
    markDirty(false)
    toastOk(zhCN.toast.saved)
    emit('saved')
    // Reload to pick up the new baseline hash for the next save.
    const session = await api.openEditSession(props.assetId)
    openedHash.value = session.openedHash
  } catch (cause) {
    const conflict = api.readEditConflict(cause)
    if (conflict) {
      openDialog('edit-conflict', {
        assetId: props.assetId,
        name: props.name,
        relPath: props.relPath,
        myContent: content,
        theirContent: conflict.content,
        theirHash: conflict.hash,
        resolve: async (action, copyPath) => {
          if (action === 'overwrite') {
            await save(true)
            return
          }
          if (action === 'save-as' && copyPath) {
            await saveCopy(copyPath, content)
            return
          }
          await open()
        },
      })
      return
    }
    reportError(cause)
  } finally {
    saving.value = false
  }
}

/** Writes the buffer to a new path without touching the original file. */
async function saveCopy(targetPath: string, content: string): Promise<void> {
  try {
    await api.makeDir(targetPath.split('/').slice(0, -1).join('/'))
    const file = new File([content], targetPath.split('/').pop() ?? 'copy.md', {
      type: props.kind === 'markdown' ? 'text/markdown' : 'text/plain',
    })
    const dir = targetPath.split('/').slice(0, -1).join('/')
    await api.importFiles([file], dir)
    toastOk(zhCN.dialog.conflictSaveAsSuccess.replace('{path}', targetPath))
    markDirty(false)
  } catch (cause) {
    reportError(cause)
  }
}

function revert(): void {
  void open()
}

/** Inserts a linker reference at the cursor through the target picker. */
function insertRef(): void {
  openDialog('target-picker', {
    allowVersion: true,
    onPick: (target) => {
      if (!view) return
      const snippet = buildReference({
        fromDir: props.relPath.split('/').slice(0, -1).join('/'),
        targetPath: target.relPath,
        label: target.name,
        meta: { assetId: target.assetId, versionId: target.versionId, name: target.name },
        isImage: target.kind === 'image',
      })
      const { from } = view.state.selection.main
      view.dispatch({
        changes: { from, to: from, insert: snippet },
        selection: { anchor: from + snippet.length },
      })
      view.focus()
    },
  })
}

function clientId(): string {
  const KEY = 'linker.clientId'
  try {
    const existing = sessionStorage.getItem(KEY)
    if (existing) return existing
    const fresh = `c-${Math.random().toString(36).slice(2)}-${Date.now()}`
    sessionStorage.setItem(KEY, fresh)
    return fresh
  } catch {
    return 'c-fallback'
  }
}

function onGlobalSave(event: Event): void {
  void event
  void save()
}

function onKeydown(event: KeyboardEvent): void {
  const mod = event.ctrlKey || event.metaKey
  if (mod && event.key.toLowerCase() === 's') {
    event.preventDefault()
    void save()
  }
}

onMounted(() => {
  void open()
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('linker:save-active', onGlobalSave)
})

onBeforeUnmount(() => {
  view?.destroy()
  view = null
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('linker:save-active', onGlobalSave)
  void api.closeEditSession(props.assetId).catch(() => undefined)
})

watch(
  () => props.assetId,
  () => {
    void open()
  },
)
</script>

<template>
  <div class="editor">
    <div class="bar">
      <span class="kind chip">{{ kindText(kind) }}</span>
      <span class="path truncate mono" :title="relPath">{{ relPath }}</span>
      <span class="stats mono">
        {{ zhCN.preview.editorLines.replace('{n}', String(stats.lines)) }} ·
        {{ zhCN.preview.editorChars.replace('{n}', String(stats.chars)) }}
      </span>

      <div class="grow" />

      <span v-if="dirty" class="badge tone-warn">{{ zhCN.preview.editorDirty }}</span>
      <span v-else-if="saving" class="badge tone-info">{{ zhCN.preview.editorSaving }}</span>
      <span v-else class="badge tone-ok">{{ zhCN.preview.editorSaved }}</span>

      <template v-if="!readOnly">
        <button class="btn is-sm" :disabled="saving || !dirty" @click="insertRef">
          {{ zhCN.preview.editorInsertRef }}
        </button>
        <button class="btn is-sm" :disabled="saving || !dirty" @click="revert">
          {{ zhCN.preview.editorRevert }}
        </button>
        <button class="btn is-sm is-primary" :disabled="saving || !dirty" @click="save()">
          <span v-if="saving" class="spinner" />
          {{ zhCN.preview.editorSave }}
        </button>
      </template>
      <span v-else class="badge tone-muted">{{ zhCN.preview.readOnlyVersion }}</span>
    </div>

    <div class="surface">
      <p v-if="loading" class="state">{{ zhCN.preview.editorLoading }}</p>
      <div v-else-if="loadError" class="state error">
        <p>{{ loadError }}</p>
        <button class="btn is-sm" @click="open">{{ zhCN.app.retry }}</button>
      </div>
      <div v-show="!loading && !loadError" ref="host" class="cm-host" />
    </div>
  </div>
</template>

<style scoped>
.editor {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.bar {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  height: var(--toolbar-h);
  flex: none;
  padding: 0 var(--sp-4);
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
}

.path {
  max-width: 320px;
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.stats {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  white-space: nowrap;
}

.grow {
  flex: 1;
}

.surface {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.cm-host {
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.cm-host :deep(.cm-editor) {
  height: 100%;
}

.state {
  padding: var(--sp-7);
  color: var(--fg-muted);
}

.state.error {
  color: var(--danger);
  display: flex;
  flex-direction: column;
  gap: var(--sp-3);
  align-items: flex-start;
}
</style>
