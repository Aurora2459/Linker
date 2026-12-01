<script setup lang="ts">
/**
 * Relations panel.
 *
 * Three distinctions are structural, not cosmetic (docs/BEHAVIOR.md §3-4):
 *  - out edges vs in edges are separate groups
 *  - an endpoint may be the file itself or one specific version
 *  - `manual` relations are editable here; `inline` relations come from the
 *    Markdown body and only show up with a jump-to-source hint, because
 *    deleting one means editing the text, not deleting a relation
 *
 * That is why inline rows have no delete button at all: mixing the two into one
 * "delete" action is exactly what the spec forbids.
 */

import type { AssetKind, InlineRef, Relation, RelationBundle } from '@/api/types'
import * as api from '@/api/client'
import { reportError, toastOk } from '@/stores/toast'
import { openDialog } from './dialogState'
import { openVersionTab } from './actions'
import zhCN from '@/locales/zh-CN'

const props = defineProps<{
  bundle: RelationBundle<Relation>
  inlineBundle: RelationBundle<InlineRef>
  /** Asset the panel currently describes. */
  assetId: string
  /** Set when a historical version is being shown. */
  versionId: string | null
  versionName: string | null
  disabled: boolean
}>()

const emit = defineEmits<{ changed: [] }>()

function isVersionEndpoint(versionId: string | null): boolean {
  return versionId !== null
}

function endpointPath(endpoint: { assetPath: string }): string {
  return endpoint.assetPath
}

/** Jumps to the other side of a relation, pinned to its version when set. */
function openEndpoint(endpoint: {
  assetId: string
  assetPath: string
  assetName: string
  versionId: string | null
  versionName: string | null
  kind?: AssetKind | null
}): void {
  if (endpoint.versionId) {
    openVersionTab({
      assetId: endpoint.assetId,
      relPath: endpoint.assetPath,
      name: endpoint.assetName,
      kind: endpoint.kind ?? 'other',
      versionId: endpoint.versionId,
      versionName: endpoint.versionName ?? '',
    })
    return
  }
  window.dispatchEvent(
    new CustomEvent('linker:open-asset', {
      detail: { assetId: endpoint.assetId, relPath: endpoint.assetPath, name: endpoint.assetName },
    }),
  )
}

function addRelation(direction: 'out' | 'in'): void {
  openDialog('relation', {
    mode: 'create',
    assetId: props.assetId,
    versionId: props.versionId,
    direction,
    target: null,
    label: '',
    description: '',
    relationId: null,
  })
}

function editRelation(relation: Relation, direction: 'out' | 'in'): void {
  const other = direction === 'out' ? relation.target : relation.source
  openDialog('relation', {
    mode: 'edit',
    assetId: props.assetId,
    versionId: props.versionId,
    direction,
    target: {
      assetId: other.assetId,
      relPath: other.assetPath,
      name: other.assetName,
      kind: (other.kind as 'other') ?? 'other',
      versionId: other.versionId,
      versionName: other.versionName,
    },
    label: relation.label ?? '',
    description: relation.description ?? '',
    relationId: relation.id,
  })
}

async function removeRelation(relation: Relation): Promise<void> {
  if (props.disabled) return
  try {
    await api.deleteRelation(relation.id)
    toastOk(zhCN.dialog.relationDeleted)
    emit('changed')
  } catch (cause) {
    reportError(cause)
  }
}
</script>

<template>
  <div class="relations">
    <!-- Manual, out -->
    <section class="group">
      <header class="group-head">
        <h4 class="group-title">{{ zhCN.detail.relationsOut }}</h4>
        <button class="mini-add" :title="zhCN.detail.addRelation" :disabled="disabled" @click="addRelation('out')">
          +
        </button>
      </header>

      <p v-if="bundle.out.length === 0" class="group-empty">{{ zhCN.detail.relationsEmpty }}</p>

      <ul v-else class="rows">
        <li v-for="relation in bundle.out" :key="relation.id" class="row">
          <button class="row-main" @click="openEndpoint(relation.target)">
            <span class="row-name truncate">{{ relation.target.assetName }}</span>
            <span class="row-sub">
              <span v-if="isVersionEndpoint(relation.target.versionId)" class="badge tone-accent">
                {{ relation.target.versionName }}
              </span>
              <span v-else class="badge tone-muted">{{ zhCN.detail.relationFileLevel }}</span>
              <span v-if="relation.label" class="chip">{{ relation.label }}</span>
            </span>
            <span class="row-path truncate mono" :title="endpointPath(relation.target)">
              {{ endpointPath(relation.target) }}
            </span>
          </button>
          <div class="row-actions">
            <button class="mini" :title="zhCN.app.edit" :disabled="disabled" @click="editRelation(relation, 'out')">
              ✎
            </button>
            <button
              class="mini danger"
              :title="zhCN.app.delete"
              :disabled="disabled"
              @click="removeRelation(relation)"
            >
              🗑
            </button>
          </div>
        </li>
      </ul>
    </section>

    <!-- Manual, in -->
    <section class="group">
      <header class="group-head">
        <h4 class="group-title">{{ zhCN.detail.relationsIn }}</h4>
        <button class="mini-add" :title="zhCN.detail.addRelation" :disabled="disabled" @click="addRelation('in')">
          +
        </button>
      </header>

      <p v-if="bundle.in.length === 0" class="group-empty">{{ zhCN.detail.relationsEmpty }}</p>

      <ul v-else class="rows">
        <li v-for="relation in bundle.in" :key="relation.id" class="row">
          <button class="row-main" @click="openEndpoint(relation.source)">
            <span class="row-name truncate">{{ relation.source.assetName }}</span>
            <span class="row-sub">
              <span v-if="isVersionEndpoint(relation.source.versionId)" class="badge tone-accent">
                {{ relation.source.versionName }}
              </span>
              <span v-else class="badge tone-muted">{{ zhCN.detail.relationFileLevel }}</span>
              <span v-if="relation.label" class="chip">{{ relation.label }}</span>
            </span>
            <span class="row-path truncate mono" :title="endpointPath(relation.source)">
              {{ endpointPath(relation.source) }}
            </span>
          </button>
          <div class="row-actions">
            <button class="mini" :title="zhCN.app.edit" :disabled="disabled" @click="editRelation(relation, 'in')">
              ✎
            </button>
            <button
              class="mini danger"
              :title="zhCN.app.delete"
              :disabled="disabled"
              @click="removeRelation(relation)"
            >
              🗑
            </button>
          </div>
        </li>
      </ul>
    </section>

    <!-- Inline refs: read-only here, edited in the body -->
    <section v-if="inlineBundle.out.length > 0 || inlineBundle.in.length > 0" class="group inline-group">
      <header class="group-head">
        <h4 class="group-title">{{ zhCN.detail.inlineRefs }}</h4>
        <span class="badge tone-info">{{ zhCN.detail.originInline }}</span>
      </header>
      <p class="group-hint">{{ zhCN.detail.originInlineHint }}</p>

      <ul class="rows">
        <li v-for="ref in inlineBundle.out" :key="ref.id" class="row">
          <button class="row-main" @click="openEndpoint(ref.target)">
            <span class="row-name truncate">{{ ref.target.assetName }}</span>
            <span class="row-sub">
              <span class="badge tone-muted">{{ zhCN.detail.inlineRefsOut }}</span>
              <span v-if="isVersionEndpoint(ref.target.versionId)" class="badge tone-accent">
                {{ ref.target.versionName }}
              </span>
              <span v-if="ref.occurrence > 1" class="chip mono">×{{ ref.occurrence }}</span>
            </span>
            <span class="row-path truncate mono">{{ endpointPath(ref.target) }}</span>
          </button>
        </li>
        <li v-for="ref in inlineBundle.in" :key="`in-${ref.id}`" class="row">
          <button class="row-main" @click="openEndpoint(ref.source)">
            <span class="row-name truncate">{{ ref.source.assetName }}</span>
            <span class="row-sub">
              <span class="badge tone-muted">{{ zhCN.detail.inlineRefsIn }}</span>
              <span v-if="isVersionEndpoint(ref.source.versionId)" class="badge tone-accent">
                {{ ref.source.versionName }}
              </span>
              <span v-if="ref.occurrence > 1" class="chip mono">×{{ ref.occurrence }}</span>
            </span>
            <span class="row-path truncate mono">{{ endpointPath(ref.source) }}</span>
          </button>
        </li>
      </ul>
    </section>

    <p v-if="versionId" class="showing hint">
      {{ zhCN.detail.shownVersion }}：{{ versionName ?? zhCN.app.none }}
    </p>
  </div>
</template>

<style scoped>
.relations {
  display: flex;
  flex-direction: column;
  gap: var(--sp-4);
}

.group {
  display: flex;
  flex-direction: column;
  gap: var(--sp-2);
}

.group-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--sp-3);
}

.group-title {
  font-size: var(--fs-xs);
  font-weight: 600;
  color: var(--fg-muted);
  text-transform: uppercase;
  letter-spacing: 0.04em;
}

.mini-add {
  width: 18px;
  height: 18px;
  border-radius: var(--r-sm);
  border: 1px dashed var(--border-strong);
  color: var(--fg-muted);
  font-size: var(--fs-sm);
  line-height: 1;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.mini-add:hover:not(:disabled) {
  border-color: var(--accent);
  color: var(--accent);
}

.mini-add:disabled {
  opacity: 0.35;
  cursor: default;
}

.group-empty,
.group-hint {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.rows {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--sp-2);
  border-radius: var(--r-md);
  border: 1px solid transparent;
}

.row:hover {
  background: var(--bg-hover);
}

.row-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: var(--sp-2) var(--sp-3);
  text-align: left;
}

.row-name {
  font-size: var(--fs-md);
  color: var(--fg);
}

.row-sub {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: var(--sp-1);
}

.row-path {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
}

.row-actions {
  display: flex;
  gap: 1px;
  padding-right: var(--sp-2);
  flex: none;
  opacity: 0;
}

.row:hover .row-actions {
  opacity: 1;
}

.mini {
  width: 20px;
  height: 20px;
  border-radius: var(--r-sm);
  font-size: var(--fs-xs);
  color: var(--fg-muted);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.mini:hover:not(:disabled) {
  background: var(--bg-active);
  color: var(--fg-strong);
}

.mini:disabled {
  opacity: 0.3;
  cursor: default;
}

.mini.danger:hover {
  color: var(--danger);
}

.inline-group {
  padding-top: var(--sp-2);
  border-top: 1px solid var(--border-subtle);
}

.showing {
  font-size: var(--fs-xs);
  color: var(--fg-faint);
  display: flex;
  align-items: center;
  gap: var(--sp-2);
}

.sep {
  opacity: 0.5;
}
</style>
