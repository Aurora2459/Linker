<script setup lang="ts">
/**
 * Markdown preview.
 *
 * Two hard requirements (docs/API.md §12, docs/BEHAVIOR.md §5):
 *  - nothing leaving this component may carry a script: every render goes
 *    through DOMPurify, and remote resources are never fetched
 *  - relative image/link targets resolve against the *directory of the file
 *    containing them*, not the snapshot storage path
 *
 * `linker:` references become clickable elements carrying
 * `data-linker-asset` / `data-linker-version`, so a click opens the exact
 * version a reference was written against.
 *
 * Plain relative images cannot be streamed by the API (it only serves asset and
 * version UUIDs), so they are resolved to an asset id through one cached
 * directory listing and only then given a `src`.
 */

import { computed, nextTick, onMounted, ref, watch, useTemplateRef } from 'vue'
import MarkdownIt from 'markdown-it'
import DOMPurify from 'dompurify'
import { dirname, normalizeRelPath } from '@/utils/path'
import { isExternalHref, parseLinkerTitle } from '@/utils/linkerRef'
import * as api from '@/api/client'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  /** Raw Markdown source. */
  source: string
  /** Project-relative path of the file, used to resolve relative targets. */
  relPath: string
}>()

const emit = defineEmits<{
  /** A linker reference was clicked. */
  open: [{ assetId: string; versionId: string | null; name: string | null }]
  /** A plain relative link resolved to an asset inside the project. */
  openPath: [{ relPath: string }]
}>()

const md = new MarkdownIt({
  html: false, // never trust raw HTML from the file
  linkify: false,
  breaks: false,
  typographer: false,
})

/** Allowlist only; unknown attributes (including every `on*`) are dropped. */
const PURIFY_CONFIG = {
  ALLOWED_TAGS: [
    'a', 'p', 'br', 'em', 'strong', 'del', 's', 'code', 'pre', 'blockquote',
    'ul', 'ol', 'li', 'h1', 'h2', 'h3', 'h4', 'h5', 'h6', 'hr',
    'table', 'thead', 'tbody', 'tr', 'th', 'td', 'img', 'span', 'div', 'sup', 'sub',
  ],
  ALLOWED_ATTR: [
    'href', 'src', 'alt', 'title', 'class',
    'data-linker-asset', 'data-linker-version', 'data-linker-name',
    'data-linker-missing', 'data-rel', 'colspan', 'rowspan',
  ],
  ALLOW_DATA_ATTR: false,
  FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form', 'input', 'link', 'meta'],
  FORBID_ATTR: ['onerror', 'onload', 'onclick', 'style', 'srcset'],
}

/** Directory listing cache: `getTree(dir)` -> assetId by relative path. */
const dirCache = new Map<string, Map<string, string>>()
const missingTargets = ref<Record<string, boolean>>({})
const root = useTemplateRef<HTMLElement>('root')

function escapeHtml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
}

/** Resolves a relative Markdown destination to a project-relative path. */
function resolveRelative(href: string, baseDir: string): string | null {
  if (!href) return null
  if (isExternalHref(href)) return null
  let decoded = href
  try {
    decoded = decodeURIComponent(href)
  } catch {
    decoded = href
  }
  const stack = baseDir ? baseDir.split('/').filter(Boolean) : []
  for (const part of decoded.split('/').filter(Boolean)) {
    if (part === '.') continue
    if (part === '..') stack.pop()
    else stack.push(part)
  }
  const joined = normalizeRelPath(stack.join('/'))
  return joined || null
}

interface RenderEnv {
  baseDir: string
}

md.renderer.rules.link_open = (tokens, index, options, env: unknown, self) => {
  const context = env as RenderEnv
  const token = tokens[index]
  if (!token) return self.renderToken(tokens, index, options)
  const href = token.attrGet('href') ?? ''
  const meta = parseLinkerTitle(token.attrGet('title'))

  // A linker reference wins over the raw path: it survives external moves.
  if (meta.isLinker) {
    token.attrSet('href', '#')
    token.attrSet('title', '')
    if (meta.assetId) token.attrSet('data-linker-asset', meta.assetId)
    if (meta.versionId) token.attrSet('data-linker-version', meta.versionId)
    if (meta.name) token.attrSet('data-linker-name', meta.name)
    return self.renderToken(tokens, index, options)
  }

  const target = resolveRelative(href, context.baseDir)
  token.attrSet('href', '#')
  if (target) token.attrSet('data-rel', target)
  else token.attrSet('data-linker-missing', 'true')
  return self.renderToken(tokens, index, options)
}

md.renderer.rules.image = (tokens, index, options, env: unknown, self) => {
  const context = env as RenderEnv
  const token = tokens[index]
  if (!token) return self.renderToken(tokens, index, options)
  const src = token.attrGet('src') ?? ''
  const meta = parseLinkerTitle(token.attrGet('title'))
  const alt = token.content || ''

  if (meta.isLinker && (meta.assetId || meta.versionId)) {
    const url = meta.versionId
      ? api.mediaVersionUrl(meta.versionId)
      : api.mediaAssetUrl(meta.assetId as string)
    token.attrSet('src', url)
    token.attrSet('title', '')
    return self.renderToken(tokens, index, options)
  }

  const target = resolveRelative(src, context.baseDir)
  if (!target) {
    // A target Linker cannot serve renders as readable text rather than a
    // broken image (BEHAVIOR §4: no silent placeholders).
    return `<span class="md-missing" title="${escapeHtml(zhCN.preview.missingTargetHint)}">${escapeHtml(
      alt || zhCN.preview.missingTarget,
    )}</span>`
  }
  // `src` is filled in after mount, once the asset id is known.
  const rendered = self.renderToken(tokens, index, options)
  token.attrSet('data-rel', target)
  token.attrSet('alt', alt)
  return rendered.replace('<img', `<img data-rel="${escapeHtml(target)}"`)
}

/** Renders + sanitizes. Recomputed only when the source or path changes. */
const html = computed<string>(() => {
  const env: RenderEnv = { baseDir: dirname(props.relPath) }
  const raw = md.render(props.source ?? '', env)
  // DOMPurify is the only path from Markdown into the DOM.
  return DOMPurify.sanitize(raw, PURIFY_CONFIG) as unknown as string
})

const hasContent = computed(() => (props.source ?? '').trim().length > 0)

async function assetIdFor(target: string): Promise<string | null> {
  const dir = dirname(target)
  let map = dirCache.get(dir)
  if (!map) {
    try {
      const response = await api.getTree(dir)
      map = new Map<string, string>()
      for (const entry of response.entries ?? []) {
        if (entry.assetId) map.set(entry.relPath, entry.assetId)
      }
      dirCache.set(dir, map)
    } catch {
      return null
    }
  }
  return map.get(target) ?? null
}

/** Fills in `src` for relative images and flags links to missing targets. */
async function resolveRelativeTargets(): Promise<void> {
  const host = root.value
  if (!host) return

  const images = Array.from(host.querySelectorAll<HTMLImageElement>('img[data-rel]'))
  for (const image of images) {
    if (image.src) continue
    const target = image.dataset['rel'] ?? ''
    if (!target) continue
    const id = await assetIdFor(target)
    if (id) {
      image.src = api.mediaAssetUrl(id)
    } else {
      missingTargets.value = { ...missingTargets.value, [target]: true }
      const span = document.createElement('span')
      span.className = 'md-missing'
      span.title = zhCN.preview.missingTargetHint
      span.textContent = image.alt || target
      image.replaceWith(span)
    }
  }

  for (const anchor of Array.from(host.querySelectorAll<HTMLAnchorElement>('a[data-rel]'))) {
    const target = anchor.dataset['rel'] ?? ''
    if (!target) continue
    const id = await assetIdFor(target)
    if (!id) {
      anchor.dataset['linkerMissing'] = 'true'
    }
  }
}

function onClick(event: MouseEvent): void {
  const target = event.target as HTMLElement | null
  const anchor = target?.closest<HTMLElement>('a')
  if (!anchor) return
  event.preventDefault()

  const assetId = anchor.dataset['linkerAsset']
  if (assetId) {
    emit('open', {
      assetId,
      versionId: anchor.dataset['linkerVersion'] || null,
      name: anchor.dataset['linkerName'] || null,
    })
    return
  }
  const rel = anchor.dataset['rel']
  if (rel) emit('openPath', { relPath: rel })
}

function refresh(): void {
  void nextTick(() => {
    void resolveRelativeTargets()
  })
}

watch(html, () => {
  missingTargets.value = {}
  refresh()
})

onMounted(() => {
  refresh()
})
</script>

<template>
  <div ref="root" class="markdown">
    <p v-if="!hasContent" class="md-empty hint">{{ zhCN.preview.loadFailedHint }}</p>
    <article class="md-body" @click="onClick" v-html="html" />
  </div>
</template>

<style scoped>
.markdown {
  height: 100%;
  overflow: auto;
  padding: var(--sp-6) var(--sp-8);
}

.md-empty {
  padding: var(--sp-6) 0;
}

.md-body {
  max-width: 78ch;
  margin: 0 auto;
  font-size: var(--fs-md);
  line-height: var(--lh-relaxed);
  color: var(--fg);
  word-wrap: break-word;
}

.md-body :deep(h1),
.md-body :deep(h2),
.md-body :deep(h3),
.md-body :deep(h4) {
  margin: 1.4em 0 0.6em;
  line-height: var(--lh-tight);
  color: var(--fg-strong);
  font-weight: 600;
}

.md-body :deep(h1) {
  font-size: 1.6em;
  border-bottom: 1px solid var(--border);
  padding-bottom: 0.3em;
}

.md-body :deep(h2) {
  font-size: 1.32em;
}

.md-body :deep(h3) {
  font-size: 1.12em;
}

.md-body :deep(p) {
  margin: 0.75em 0;
}

.md-body :deep(a) {
  color: var(--fg-link);
  cursor: pointer;
}

.md-body :deep(a:hover) {
  text-decoration: underline;
}

.md-body :deep(a[data-linker-asset]) {
  border-bottom: 1px dashed var(--accent);
  text-decoration: none;
}

.md-body :deep(a[data-linker-missing='true']) {
  color: var(--fg-faint);
  text-decoration: line-through;
}

.md-body :deep(img) {
  max-width: 100%;
  height: auto;
  border-radius: var(--r-md);
  background: var(--bg-panel-2);
  display: block;
  margin: 0.8em 0;
}

.md-body :deep(code) {
  font-family: var(--font-mono);
  font-size: 0.9em;
  padding: 0.15em 0.35em;
  border-radius: var(--r-sm);
  background: var(--bg-code);
}

.md-body :deep(pre) {
  padding: var(--sp-4) var(--sp-5);
  border-radius: var(--r-md);
  background: var(--bg-code);
  border: 1px solid var(--border-subtle);
  overflow-x: auto;
}

.md-body :deep(pre code) {
  padding: 0;
  background: none;
}

.md-body :deep(blockquote) {
  margin: 0.8em 0;
  padding: 0.2em 0 0.2em 1em;
  border-left: 3px solid var(--border-strong);
  color: var(--fg-muted);
}

.md-body :deep(ul),
.md-body :deep(ol) {
  padding-left: 1.6em;
  margin: 0.6em 0;
}

.md-body :deep(li) {
  margin: 0.25em 0;
}

.md-body :deep(table) {
  border-collapse: collapse;
  margin: 0.9em 0;
  font-size: var(--fs-sm);
}

.md-body :deep(th),
.md-body :deep(td) {
  border: 1px solid var(--border);
  padding: var(--sp-2) var(--sp-4);
  text-align: left;
}

.md-body :deep(th) {
  background: var(--bg-panel-2);
  font-weight: 600;
}

.md-body :deep(hr) {
  border: none;
  border-top: 1px solid var(--border);
  margin: 1.4em 0;
}

.md-body :deep(.md-missing) {
  display: inline-flex;
  align-items: center;
  color: var(--fg-faint);
  border: 1px dashed var(--border-strong);
  border-radius: var(--r-sm);
  padding: 0 var(--sp-2);
  font-size: var(--fs-sm);
}
</style>
