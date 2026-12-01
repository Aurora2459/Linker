/**
 * Single typed HTTP client for the frozen Linker API (docs/API.md).
 *
 * Responsibilities kept in this one module:
 *  - relative base ('./api/...') so the bundle works embedded at any mount point
 *  - X-Linker-Request CSRF header on every request
 *  - normalized LinkerApiError with {code,message} straight from the server
 *  - no silent failures: every non-2xx throws
 */

import type {
  AssetBrief,
  AssetDetail,
  AssetListResponse,
  AssetQueryParams,
  BatchResult,
  BatchTagsBody,
  CreateRelationBody,
  EditSaveBody,
  EditSaveResult,
  EditSession,
  EditSessionInfo,
  Entry,
  GraphView,
  HealthInfo,
  ImportConflictBody,
  InlineRef,
  InlineResolveResult,
  IntegrityReport,
  ListParams,
  ListResponse,
  PickResult,
  ProjectInfo,
  RecentProject,
  Relation,
  RelationBundle,
  RestoreBody,
  SearchResponse,
  StatusInfo,
  Tag,
  TreeResponse,
  UpdateRelationBody,
  UpdateTagBody,
  VersionDeleteRefs,
  VersionDetail,
  VersionInfo,
} from './types'

/** Base path: always relative, so the app runs at `/` or any embedded prefix. */
const API_BASE = 'api'

/** Header the server requires for state-changing requests (CSRF guard). */
const CSRF_HEADER = 'X-Linker-Request'
const CSRF_VALUE = '1'

/** Error carrying the server's machine code so callers can branch on status/code. */
export class LinkerApiError extends Error {
  readonly code: string
  readonly status: number
  /** Extra parsed body, used by 409 handlers (conflict lists, refs, current revision). */
  readonly body: unknown

  constructor(code: string, message: string, status: number, body: unknown) {
    super(message)
    this.name = 'LinkerApiError'
    this.code = code
    this.status = status
    this.body = body
  }

  get isConflict(): boolean {
    return this.status === 409
  }
}

export interface RequestOptions {
  method?: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'
  /** JSON body; serialized automatically. */
  json?: unknown
  /** Multipart body; sent as-is (browser sets the boundary). */
  form?: FormData
  /** Extra query params; null/undefined/'' entries are dropped. */
  query?: Record<string, string | number | boolean | null | undefined>
  /** Abort signal for cancellation of superseded requests. */
  signal?: AbortSignal
}

function buildUrl(path: string, query?: RequestOptions['query']): string {
  const url = `${API_BASE}/${path.replace(/^\/+/, '')}`
  if (!query) return url
  const usp = new URLSearchParams()
  for (const [key, value] of Object.entries(query)) {
    if (value === null || value === undefined || value === '') continue
    usp.append(key, String(value))
  }
  const qs = usp.toString()
  return qs ? `${url}?${qs}` : url
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null
}

function readString(source: Record<string, unknown>, key: string): string | null {
  const value = source[key]
  return typeof value === 'string' ? value : null
}

/** Pulls {code,message} out of an error response without trusting its shape. */
async function parseErrorBody(response: Response): Promise<{ code: string; message: string; raw: unknown }> {
  let raw: unknown = null
  let text = ''
  try {
    text = await response.text()
  } catch {
    text = ''
  }
  if (text) {
    try {
      raw = JSON.parse(text) as unknown
    } catch {
      raw = null
    }
  }
  if (isRecord(raw)) {
    const code = readString(raw, 'code')
    const message = readString(raw, 'message')
    return {
      code: code ?? `http-${response.status}`,
      message: message ?? text.slice(0, 500) ?? '',
      raw,
    }
  }
  return {
    code: `http-${response.status}`,
    message: text.slice(0, 500) || response.statusText || `HTTP ${response.status}`,
    raw,
  }
}

async function readJson<T>(response: Response): Promise<T> {
  if (response.status === 204) return undefined as T
  const text = await response.text()
  if (!text) return undefined as T
  return JSON.parse(text) as T
}

async function request<T>(path: string, options: RequestOptions = {}): Promise<T> {
  const { method = 'GET', json, form, query, signal } = options
  const headers: Record<string, string> = { [CSRF_HEADER]: CSRF_VALUE }
  const init: RequestInit = { method, headers, credentials: 'same-origin', signal }

  if (json !== undefined) {
    headers['Content-Type'] = 'application/json'
    init.body = JSON.stringify(json)
  } else if (form) {
    init.body = form
  }

  let response: Response
  try {
    response = await fetch(buildUrl(path, query), init)
  } catch (error) {
    if (error instanceof DOMException && error.name === 'AbortError') throw error
    const reason = error instanceof Error ? error.message : String(error)
    throw new LinkerApiError('network', `无法连接本地服务：${reason}`, 0, null)
  }

  if (!response.ok) {
    const parsed = await parseErrorBody(response)
    throw new LinkerApiError(parsed.code, parsed.message, response.status, parsed.raw)
  }

  return readJson<T>(response)
}

/* ------------------------------------------------------------------ */
/* §1 应用与项目                                                        */
/* ------------------------------------------------------------------ */

export function getHealth(): Promise<HealthInfo> {
  return request<HealthInfo>('health')
}

export function getStatus(): Promise<StatusInfo> {
  return request<StatusInfo>('status')
}

export function getProject(): Promise<ProjectInfo | null> {
  return request<ProjectInfo | null>('project')
}

export function openProject(path: string): Promise<ProjectInfo | null> {
  return request<ProjectInfo | null>('project/open', { method: 'POST', json: { path } })
}

export function pickProject(): Promise<PickResult> {
  return request<PickResult>('project/pick', { method: 'POST' })
}

export function closeProject(): Promise<void> {
  return request<void>('project/close', { method: 'POST' })
}

export function getRecentProjects(): Promise<RecentProject[]> {
  return request<RecentProject[]>('project/recent')
}

export function getIntegrity(): Promise<IntegrityReport> {
  return request<IntegrityReport>('project/integrity')
}

export function cleanupIntegrity(): Promise<void> {
  return request<void>('project/integrity/cleanup', { method: 'POST' })
}

/* ------------------------------------------------------------------ */
/* §2 文件树与浏览                                                      */
/* ------------------------------------------------------------------ */

export function getTree(path: string, signal?: AbortSignal): Promise<TreeResponse> {
  return request<TreeResponse>('tree', { query: { path }, signal })
}

export function listDirectory(params: ListParams, signal?: AbortSignal): Promise<ListResponse> {
  return request<ListResponse>('list', {
    query: {
      path: params.path,
      sort: params.sort,
      order: params.order,
      tag: params.tag,
      q: params.q,
      status: params.status,
    },
    signal,
  })
}

export function listAssets(params: AssetQueryParams, signal?: AbortSignal): Promise<AssetListResponse> {
  return request<AssetListResponse>('assets', {
    query: {
      path: params.path,
      tag: params.tag,
      q: params.q,
      status: params.status,
      limit: params.limit,
      offset: params.offset,
    },
    signal,
  })
}

export function getAsset(id: string, signal?: AbortSignal): Promise<AssetDetail> {
  return request<AssetDetail>(`asset/${encodeURIComponent(id)}`, { signal })
}

export function search(q: string, signal?: AbortSignal): Promise<SearchResponse> {
  return request<SearchResponse>('search', { query: { q }, signal })
}

/* ------------------------------------------------------------------ */
/* §3 文件操作                                                          */
/* ------------------------------------------------------------------ */

export function makeDir(path: string): Promise<void> {
  return request<void>('fs/mkdir', { method: 'POST', json: { path } })
}

export function renamePath(path: string, newName: string): Promise<void> {
  return request<void>('fs/rename', { method: 'POST', json: { path, newName } })
}

export function movePath(path: string, destDir: string): Promise<void> {
  return request<void>('fs/move', { method: 'POST', json: { path, destDir } })
}

/** 复制到目标目录。源不动；副本以新身份登记，不继承历史。 */
export function copyPath(path: string, destDir: string): Promise<void> {
  return request<void>('fs/copy', { method: 'POST', json: { path, destDir } })
}

export function deletePaths(paths: string[], toTrash: boolean): Promise<void> {
  return request<void>('fs/delete', { method: 'POST', json: { paths, toTrash } })
}

export function importFiles(files: File[], dir: string): Promise<Entry[]> {
  const form = new FormData()
  form.append('dir', dir)
  for (const file of files) form.append('file', file, file.name)
  return request<Entry[]>('fs/import', { method: 'POST', form })
}

export function openExternal(target: { assetId?: string; path?: string }): Promise<void> {
  return request<void>('fs/open-external', { method: 'POST', json: target })
}

export function revealInFolder(target: { assetId?: string; path?: string }): Promise<void> {
  return request<void>('fs/reveal', { method: 'POST', json: target })
}

export function rescanProject(): Promise<void> {
  return request<void>('fs/rescan', { method: 'POST' })
}

/* ------------------------------------------------------------------ */
/* §4 文件资产详情                                                      */
/* ------------------------------------------------------------------ */

export function saveNewVersion(id: string, body: { displayName?: string; note?: string }): Promise<VersionInfo> {
  return request<VersionInfo>(`asset/${encodeURIComponent(id)}/version`, { method: 'POST', json: body })
}

export function versionFromFile(
  id: string,
  body: { sourcePath: string; displayName?: string; note?: string },
): Promise<VersionInfo> {
  return request<VersionInfo>(`asset/${encodeURIComponent(id)}/version/from-file`, { method: 'POST', json: body })
}

export function enableVersioning(id: string): Promise<void> {
  return request<void>(`asset/${encodeURIComponent(id)}/enable-versioning`, { method: 'POST' })
}

export function rebindAsset(id: string, path: string): Promise<void> {
  return request<void>(`asset/${encodeURIComponent(id)}/rebind`, { method: 'POST', json: { path } })
}

export function dismissRebind(id: string): Promise<void> {
  return request<void>(`asset/${encodeURIComponent(id)}/dismiss-rebind`, { method: 'POST' })
}

export function setAssetTags(id: string, tags: string[]): Promise<Tag[]> {
  return request<Tag[]>(`asset/${encodeURIComponent(id)}/tags`, { method: 'PUT', json: { tags } })
}

/* ------------------------------------------------------------------ */
/* §5 版本                                                              */
/* ------------------------------------------------------------------ */

export function getVersion(id: string): Promise<VersionDetail> {
  return request<VersionDetail>(`version/${encodeURIComponent(id)}`)
}

/** URL for streaming a version snapshot (GET /api/version/:id/content). */
export function versionContentUrl(
  id: string,
  opts: { disposition?: 'inline' | 'attachment'; name?: string } = {},
): string {
  const usp = new URLSearchParams()
  if (opts.disposition) usp.append('disposition', opts.disposition)
  if (opts.name) usp.append('name', opts.name)
  const qs = usp.toString()
  return `${API_BASE}/version/${encodeURIComponent(id)}/content${qs ? `?${qs}` : ''}`
}

/** URL for downloading a version copy (GET /api/version/:id/download). */
export function versionDownloadUrl(id: string): string {
  return `${API_BASE}/version/${encodeURIComponent(id)}/download`
}

export function restoreVersion(id: string, body: RestoreBody): Promise<void> {
  return request<void>(`version/${encodeURIComponent(id)}/restore`, { method: 'POST', json: body })
}

export function updateVersion(id: string, body: { displayName?: string; note?: string }): Promise<VersionInfo> {
  return request<VersionInfo>(`version/${encodeURIComponent(id)}`, { method: 'PATCH', json: body })
}

export function deleteVersion(id: string): Promise<void> {
  return request<void>(`version/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

/* ------------------------------------------------------------------ */
/* §6 关联                                                              */
/* ------------------------------------------------------------------ */

export function createRelation(body: CreateRelationBody): Promise<Relation> {
  return request<Relation>('relation', { method: 'POST', json: body })
}

export function updateRelation(id: string, body: UpdateRelationBody): Promise<Relation> {
  return request<Relation>(`relation/${encodeURIComponent(id)}`, { method: 'PATCH', json: body })
}

export function deleteRelation(id: string): Promise<void> {
  return request<void>(`relation/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

/** 整图：所有有关系的节点与边，一次取回。 */
export function getGraph(signal?: AbortSignal): Promise<GraphView> {
  return request<GraphView>('graph', { signal })
}

export function getRelations(
  params: { assetId: string; versionId?: string | null },
  signal?: AbortSignal,
): Promise<RelationBundle<Relation>> {
  return request<RelationBundle<Relation>>('relation/for', {
    query: { assetId: params.assetId, versionId: params.versionId },
    signal,
  })
}

/* ------------------------------------------------------------------ */
/* §7 标签                                                              */
/* ------------------------------------------------------------------ */

export function getTags(signal?: AbortSignal): Promise<Tag[]> {
  return request<Tag[]>('tags', { signal })
}

export function createTag(name: string, color?: string | null): Promise<Tag> {
  return request<Tag>('tags', { method: 'POST', json: { name, color } })
}

/** Renames and/or recolours a tag. Omitted fields are left untouched (API.md §7). */
export function updateTag(id: string, body: UpdateTagBody): Promise<Tag> {
  return request<Tag>(`tags/${encodeURIComponent(id)}`, { method: 'PATCH', json: body })
}

export function deleteTag(id: string): Promise<void> {
  return request<void>(`tags/${encodeURIComponent(id)}`, { method: 'DELETE' })
}

/* ------------------------------------------------------------------ */
/* §7b 批量操作                                                         */
/* ------------------------------------------------------------------ */

/**
 * Batch endpoints are not all-or-nothing (API.md §7b): every item is attempted
 * and each failure comes back in `failed`, so callers must surface it.
 */
export function batchEnableVersioning(assetIds: string[]): Promise<BatchResult> {
  return request<BatchResult>('batch/enable-versioning', { method: 'POST', json: { assetIds } })
}

export function batchTags(body: BatchTagsBody): Promise<BatchResult> {
  return request<BatchResult>('batch/tags', { method: 'POST', json: body })
}

/* ------------------------------------------------------------------ */
/* §8 预览与媒体                                                        */
/* ------------------------------------------------------------------ */

/** URL for the working file stream (GET /api/media/asset/:id). */
export function mediaAssetUrl(id: string): string {
  return `${API_BASE}/media/asset/${encodeURIComponent(id)}`
}

/** URL for a version snapshot stream (GET /api/media/version/:id). */
export function mediaVersionUrl(id: string): string {
  return `${API_BASE}/media/version/${encodeURIComponent(id)}`
}

/** URL for a JPEG thumbnail (GET /api/thumb/asset/:id?size=256). */
export function thumbUrl(id: string, size = 256): string {
  return `${API_BASE}/thumb/asset/${encodeURIComponent(id)}?size=${size}`
}

export function warmThumbs(assetIds: string[]): Promise<void> {
  return request<void>('thumb/warm', { method: 'POST', json: { assetIds } })
}

/* ------------------------------------------------------------------ */
/* §9 编辑                                                              */
/* ------------------------------------------------------------------ */

export function openEditSession(assetId: string): Promise<EditSession> {
  return request<EditSession>(`edit/${encodeURIComponent(assetId)}`)
}

export function saveEdit(assetId: string, body: EditSaveBody): Promise<EditSaveResult> {
  return request<EditSaveResult>(`edit/${encodeURIComponent(assetId)}/save`, { method: 'POST', json: body })
}

export function heartbeatEdit(assetId: string): Promise<void> {
  return request<void>(`edit/${encodeURIComponent(assetId)}/heartbeat`, { method: 'POST' })
}

export function closeEditSession(assetId: string): Promise<void> {
  return request<void>(`edit/${encodeURIComponent(assetId)}/close`, { method: 'POST' })
}

export function getEditSessions(): Promise<EditSessionInfo[]> {
  return request<EditSessionInfo[]>('edit/sessions')
}

/* ------------------------------------------------------------------ */
/* §10 正文引用                                                         */
/* ------------------------------------------------------------------ */

export function getInlineRefs(
  params: { assetId: string; versionId?: string | null },
  signal?: AbortSignal,
): Promise<RelationBundle<Relation>> {
  return request<RelationBundle<Relation>>('inline/refs', {
    query: { assetId: params.assetId, versionId: params.versionId },
    signal,
  })
}

export function resolveInline(text: string): Promise<InlineResolveResult> {
  return request<InlineResolveResult>('inline/resolve', { method: 'POST', json: { text } })
}

/* ------------------------------------------------------------------ */
/* §11 事件                                                             */
/* ------------------------------------------------------------------ */

/**
 * Opens the SSE event stream. EventSource cannot set custom headers, so the
 * CSRF header is not needed (the endpoint is a read) and the session cookie
 * authenticates it. Caller owns close().
 */
export function openEventStream(): EventSource {
  return new EventSource(`${API_BASE}/events`)
}

/* ------------------------------------------------------------------ */
/* Error narrowing helpers used by dialogs                             */
/* ------------------------------------------------------------------ */

export function asApiError(error: unknown): LinkerApiError | null {
  return error instanceof LinkerApiError ? error : null
}

/** Reads the 409 import-conflict name list, or null when the body is not that shape. */
export function readImportConflict(error: unknown): ImportConflictBody | null {
  const apiError = asApiError(error)
  if (!apiError || apiError.status !== 409) return null
  const body = apiError.body
  if (!isRecord(body)) return null
  const conflict = body['conflict']
  if (!Array.isArray(conflict)) return null
  const names = conflict.filter((item): item is string => typeof item === 'string')
  return { code: apiError.code, message: apiError.message, conflict: names }
}

/** Reads the 409 version-delete reference lists. */
export function readVersionDeleteRefs(error: unknown): VersionDeleteRefs | null {
  const apiError = asApiError(error)
  if (!apiError || apiError.status !== 409) return null
  const body = apiError.body
  if (!isRecord(body)) return null
  const refs = body['refs']
  if (!isRecord(refs)) return null
  const relations = Array.isArray(refs['relations']) ? (refs['relations'] as Relation[]) : []
  const inlineRefs = Array.isArray(refs['inlineRefs']) ? (refs['inlineRefs'] as InlineRef[]) : []
  if (relations.length === 0 && inlineRefs.length === 0) return null
  return { relations, inlineRefs }
}

/** Reads the 409 edit-conflict `current` snapshot. */
export function readEditConflict(error: unknown): { hash: string; content: string; revision: number } | null {
  const apiError = asApiError(error)
  if (!apiError || apiError.status !== 409) return null
  const body = apiError.body
  if (!isRecord(body)) return null
  const current = body['current']
  if (!isRecord(current)) return null
  const hash = current['hash']
  const content = current['content']
  const revision = current['revision']
  if (typeof hash !== 'string' || typeof content !== 'string' || typeof revision !== 'number') return null
  return { hash, content, revision }
}

/** True when the API rejected the request because it is unknown/unimplemented. */
export function isNotImplemented(error: unknown): boolean {
  const apiError = asApiError(error)
  return apiError !== null && apiError.status === 501
}

export type { AssetDetail, AssetBrief, Entry, Relation, Tag, VersionInfo }
