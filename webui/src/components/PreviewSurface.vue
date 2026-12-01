<script setup lang="ts">
/**
 * Preview dispatcher.
 *
 * One branch per kind, and `other` is deliberately its own branch rather than a
 * fallback: an unknown format must never read as "asset unavailable"
 * (docs/UI.md §2). It shows the generic details plus an external-open entry,
 * and every management surface in the right panel stays usable.
 *
 * Historical versions are view-only here; the banner makes the difference from
 * the working file explicit, and shows the way back.
 */

import { computed, ref, watch } from 'vue'
import * as api from '@/api/client'
import MarkdownView from './MarkdownView.vue'
import TextEditor from './TextEditor.vue'
import { useAssetDetail } from '@/stores/asset'
import { setTabDirty, setTabScroll, setTabVersion, useTabs } from '@/stores/tabs'
import { openVersionTab } from './actions'
import { reportError } from '@/stores/toast'
import { formatBytes, formatDateTime } from '@/utils/format'
import { kindText } from './assetState'
import type { FileTab } from '@/stores/tabs'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{ tab: FileTab }>()

const {
  detail,
  loadAsset,
  selectVersion,
  previewAssetUrl,
  previewVersionUrl,
} = useAssetDetail()
const { activeTab } = useTabs()
void activeTab

const mode = ref<'preview' | 'edit'>('preview')
const textContent = ref('')
const textLoading = ref(false)
const textError = ref<string | null>(null)
const zoom = ref(1)
const fit = ref(true)
const scroller = ref<HTMLElement | null>(null)

/** The asset currently described by this tab (detail may lag one click behind). */
const current = computed(() => (detail.value?.id === props.tab.assetId ? detail.value : null))
const kind = computed(() => current.value?.kind ?? props.tab.kind)

const mediaUrl = computed(() => {
  if (props.tab.shownVersionId) return previewVersionUrl.value
  return previewAssetUrl.value
})

const canEdit = computed(
  () => !props.tab.readOnly && !!current.value?.editable && (kind.value === 'markdown' || kind.value === 'text'),
)

const isTextual = computed(() => kind.value === 'markdown' || kind.value === 'text')

/** Loads the raw text for preview when not editing (server-served, authorized). */
async function loadText(): Promise<void> {
  textLoading.value = true
  textError.value = null
  try {
    if (props.tab.shownVersionId) {
      const url = api.versionContentUrl(props.tab.shownVersionId, { disposition: 'inline' })
      const response = await fetch(url, { credentials: 'same-origin' })
      if (!response.ok) throw new Error(`HTTP ${response.status}`)
      textContent.value = await response.text()
      return
    }
    const session = await api.openEditSession(props.tab.assetId)
    textContent.value = session.content ?? ''
  } catch (cause) {
    textError.value = cause instanceof Error ? cause.message : zhCN.preview.loadFailed
    reportError(cause, zhCN.preview.loadFailed)
  } finally {
    textLoading.value = false
  }
}

function backToWorking(): void {
  selectVersion(null)
  setTabVersion(props.tab.id, null, null)
  void loadAsset(props.tab.assetId)
}

function onDirty(next: boolean): void {
  setTabDirty(props.tab.id, next)
}

function onSaved(): void {
  void loadAsset(props.tab.assetId)
}

/** Opens a linker reference target: the exact version, or the working file. */
function openRef(payload: { assetId: string; versionId: string | null; name: string | null }): void {
  if (payload.versionId) {
    openVersionTab({
      assetId: payload.assetId,
      relPath: payload.name ?? '',
      name: payload.name ?? '',
      kind: 'other',
      versionId: payload.versionId,
      versionName: '',
    })
    return
  }
  window.dispatchEvent(
    new CustomEvent('linker:open-asset', {
      detail: { assetId: payload.assetId, relPath: '', name: payload.name ?? '' },
    }),
  )
}

function openRelative(payload: { relPath: string }): void {
  window.dispatchEvent(new CustomEvent('linker:open-path', { detail: payload }))
}

async function openExternal(): Promise<void> {
  try {
    if (props.tab.shownVersionId) {
      // A snapshot cannot be opened in place; export a copy instead.
      window.location.href = api.versionDownloadUrl(props.tab.shownVersionId)
      return
    }
    await api.openExternal({ assetId: props.tab.assetId })
  } catch (cause) {
    reportError(cause, zhCN.toast.openExternalFailed)
  }
}

async function reveal(): Promise<void> {
  try {
    await api.revealInFolder({ assetId: props.tab.assetId })
  } catch (cause) {
    reportError(cause)
  }
}

function applyZoom(delta: number): void {
  fit.value = false
  zoom.value = Math.min(4, Math.max(0.1, Number((zoom.value + delta).toFixed(2))))
}

function toggleFit(): void {
  fit.value = !fit.value
  if (fit.value) zoom.value = 1
}

/** Restores the tab's remembered scroll offset instead of jumping to the top. */
function onScroll(): void {
  if (scroller.value) setTabScroll(props.tab.id, scroller.value.scrollTop)
}

watch(
  () => [props.tab.assetId, props.tab.shownVersionId],
  async () => {
    mode.value = 'preview'
    textContent.value = ''
    if (detail.value?.id !== props.tab.assetId) await loadAsset(props.tab.assetId)
    if (isTextual.value) await loadText()
    requestAnimationFrame(() => {
      if (scroller.value) scroller.value.scrollTop = props.tab.scrollTop
    })
  },
  { immediate: true },
)
</script>

<template>
  <section class="preview">
    <!-- Version / working banner: the two states must never look alike -->
    <div class="banner" :class="{ historical: tab.readOnly }">
      <span v-if="tab.shownVersionName" class="banner-text">
        {{ zhCN.preview.versionBanner.replace('{name}', tab.shownVersionName) }}
      </span>
      <span v-else class="banner-text">{{ zhCN.preview.workingBanner }}</span>

      <span v-if="tab.readOnly" class="badge tone-warn">{{ zhCN.preview.readOnlyVersion }}</span>

      <div class="grow" />

      <button v-if="tab.shownVersionId" class="btn is-sm" @click="backToWorking">
        {{ zhCN.preview.backToWorking }}
      </button>

      <template v-if="isTextual && !tab.readOnly && canEdit">
        <button
          class="btn is-sm"
          :class="{ 'is-primary': mode === 'edit' }"
          @click="mode = mode === 'edit' ? 'preview' : 'edit'"
        >
          {{ mode === 'edit' ? zhCN.preview.preview : zhCN.preview.edit }}
        </button>
      </template>

      <button v-if="kind === 'image'" class="icon-btn" :class="{ 'is-active': fit }" :title="zhCN.preview.fit" @click="toggleFit">
        ⤢
      </button>
      <template v-if="kind === 'image'">
        <button class="icon-btn" :title="zhCN.preview.zoomOut" @click="applyZoom(-0.2)">−</button>
        <span class="zoom mono">{{ zhCN.preview.zoomLevel.replace('{n}', String(Math.round(zoom * 100))) }}</span>
        <button class="icon-btn" :title="zhCN.preview.zoomIn" @click="applyZoom(0.2)">+</button>
      </template>

      <button class="icon-btn" :title="zhCN.detail.reveal" @click="reveal">⌖</button>
    </div>

    <div ref="scroller" class="surface" @scroll.passive="onScroll">
      <!-- ===== image ===== -->
      <div v-if="kind === 'image'" class="image-host">
        <img
          :src="mediaUrl"
          :alt="tab.name"
          :class="{ fit, zoomed: !fit }"
          :style="fit ? undefined : { transform: `scale(${zoom})` }"
          draggable="false"
        />
      </div>

      <!-- ===== video ===== -->
      <div v-else-if="kind === 'video'" class="media-host">
        <video :src="mediaUrl" controls preload="metadata" />
      </div>

      <!-- ===== audio ===== -->
      <div v-else-if="kind === 'audio'" class="media-host audio">
        <div class="audio-card">
          <span class="audio-glyph">🎵</span>
          <span class="audio-name truncate">{{ tab.name }}</span>
          <audio :src="mediaUrl" controls preload="metadata" />
        </div>
      </div>

      <!-- ===== markdown ===== -->
      <template v-else-if="kind === 'markdown'">
        <TextEditor
          v-if="mode === 'edit' && !tab.readOnly"
          :key="`edit-${tab.id}`"
          :asset-id="tab.assetId"
          :rel-path="tab.relPath"
          :name="tab.name"
          kind="markdown"
          :read-only="tab.readOnly"
          @dirty="onDirty"
          @saved="onSaved"
        />
        <div v-else-if="textLoading" class="state">{{ zhCN.browser.loading }}</div>
        <div v-else-if="textError" class="state error">
          <p>{{ zhCN.preview.loadFailed }}</p>
          <button class="btn is-sm" @click="openExternal">{{ zhCN.detail.openExternal }}</button>
        </div>
        <MarkdownView
          v-else
          :source="textContent"
          :rel-path="tab.relPath"
          @open="openRef"
          @open-path="openRelative"
        />
      </template>

      <!-- ===== text ===== -->
      <template v-else-if="kind === 'text'">
        <TextEditor
          v-if="mode === 'edit' && !tab.readOnly"
          :key="`edit-${tab.id}`"
          :asset-id="tab.assetId"
          :rel-path="tab.relPath"
          :name="tab.name"
          kind="text"
          :read-only="tab.readOnly"
          @dirty="onDirty"
          @saved="onSaved"
        />
        <div v-else-if="textLoading" class="state">{{ zhCN.browser.loading }}</div>
        <div v-else class="text-view">
          <pre class="mono">{{ textContent }}</pre>
        </div>
      </template>

      <!-- ===== other: unknown formats stay fully manageable ===== -->
      <div v-else-if="kind === 'other'" class="other">
        <div class="other-card">
          <span class="other-glyph">📦</span>
          <h2 class="other-title">{{ zhCN.preview.unsupported }}</h2>
          <p class="other-hint">{{ zhCN.preview.unsupportedHint }}</p>

          <dl class="facts">
            <div class="fact">
              <dt>{{ zhCN.detail.name }}</dt>
              <dd class="truncate" :title="tab.name">{{ tab.name }}</dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.path }}</dt>
              <dd class="truncate mono" :title="tab.relPath">{{ tab.relPath }}</dd>
            </div>
            <div v-if="current" class="fact">
              <dt>{{ zhCN.detail.size }}</dt>
              <dd class="mono">{{ formatBytes(current.size) }}</dd>
            </div>
            <div v-if="current" class="fact">
              <dt>{{ zhCN.detail.mime }}</dt>
              <dd class="truncate mono">{{ current.mime ?? zhCN.app.unknown }}</dd>
            </div>
            <div v-if="current" class="fact">
              <dt>{{ zhCN.detail.mtime }}</dt>
              <dd class="mono">{{ formatDateTime(current.mtimeMs) }}</dd>
            </div>
            <div class="fact">
              <dt>{{ zhCN.detail.kind }}</dt>
              <dd>{{ kindText(kind) }}</dd>
            </div>
          </dl>

          <div class="other-actions">
            <button class="btn is-primary" @click="openExternal">
              {{ zhCN.detail.openExternal }}
            </button>
            <button class="btn" @click="reveal">{{ zhCN.detail.reveal }}</button>
          </div>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.preview {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.banner {
  display: flex;
  align-items: center;
  gap: var(--sp-3);
  height: var(--toolbar-h);
  flex: none;
  padding: 0 var(--sp-4);
  border-bottom: 1px solid var(--border);
  background: var(--bg-panel);
  font-size: var(--fs-sm);
  color: var(--fg-muted);
}

.banner.historical {
  background: var(--bg-banner);
}

.banner-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.grow {
  flex: 1;
}

.zoom {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  min-width: 38px;
  text-align: center;
}

.surface {
  flex: 1;
  min-height: 0;
  overflow: auto;
  position: relative;
}

.image-host {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 100%;
  padding: var(--sp-6);
}

.image-host img {
  display: block;
  background: var(--bg-panel-2);
  border-radius: var(--r-md);
}

.image-host img.fit {
  max-width: 100%;
  max-height: calc(100vh - 220px);
  object-fit: contain;
}

.image-host img.zoomed {
  max-width: none;
  transform-origin: center center;
}

.media-host {
  display: flex;
  align-items: center;
  justify-content: center;
  min-height: 100%;
  padding: var(--sp-6);
}

.media-host video {
  max-width: 100%;
  max-height: calc(100vh - 220px);
  border-radius: var(--r-md);
  background: #000;
}

.audio-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: var(--sp-4);
  padding: var(--sp-8);
  border: 1px solid var(--border);
  border-radius: var(--r-lg);
  background: var(--bg-panel);
  min-width: 320px;
  max-width: 480px;
}

.audio-glyph {
  font-size: 40px;
  opacity: 0.7;
}

.audio-name {
  font-size: var(--fs-md);
  color: var(--fg-strong);
  max-width: 100%;
}

.audio-card audio {
  width: 100%;
}

.text-view {
  height: 100%;
  overflow: auto;
  padding: var(--sp-5) var(--sp-6);
}

.text-view pre {
  margin: 0;
  font-size: var(--fs-sm);
  line-height: var(--lh-relaxed);
  color: var(--fg);
  white-space: pre-wrap;
  word-break: break-word;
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

/* Unknown formats: a real panel, never an "unavailable" message */
.other {
  display: flex;
  align-items: flex-start;
  justify-content: center;
  min-height: 100%;
  padding: var(--sp-9) var(--sp-6);
}

.other-card {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
  width: min(560px, 100%);
  padding: var(--sp-7);
  background: var(--bg-panel);
  border: 1px solid var(--border);
  border-radius: var(--r-lg);
}

.other-glyph {
  font-size: 34px;
  opacity: 0.75;
}

.other-title {
  font-size: var(--fs-xl);
  font-weight: 600;
  color: var(--fg-strong);
}

.other-hint {
  font-size: var(--fs-md);
  color: var(--fg-muted);
  line-height: var(--lh-relaxed);
}

.facts {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
  margin: 0;
  padding: var(--sp-4) 0 0;
  border-top: 1px solid var(--border-subtle);
}

.fact {
  display: grid;
  grid-template-columns: 88px minmax(0, 1fr);
  gap: var(--sp-4);
  align-items: baseline;
}

.fact dt {
  font-size: var(--fs-sm);
  color: var(--fg-faint);
}

.fact dd {
  margin: 0;
  font-size: var(--fs-md);
  color: var(--fg);
  min-width: 0;
}

.other-actions {
  display: flex;
  gap: var(--sp-3);
  padding-top: var(--sp-3);
}
</style>
