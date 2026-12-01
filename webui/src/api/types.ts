/**
 * Typed models mirroring docs/API.md (v1, frozen).
 * Field names are kept exactly as the server serializes them.
 */

export type AssetKind = 'image' | 'video' | 'audio' | 'markdown' | 'text' | 'other' | 'dir'
export type AssetStatus = 'present' | 'modified' | 'missing'
export type RelationOrigin = 'manual' | 'inline'
export type SortKey = 'name' | 'mtime' | 'size'
export type SortOrder = 'asc' | 'desc'

/** API.md §1 */
export interface HealthInfo {
  ok: boolean
  version: string
}

/** API.md §1 ProjectInfo */
export interface ProjectInfo {
  id: string
  name: string
  root: string
  formatVersion: number
  readOnly: boolean
  assetCount: number
  missingCount: number
}

/** API.md §1 GET /api/status */
export interface StatusInfo {
  running: boolean
  version: string
  port: number
  project: ProjectInfo | null
}

/** API.md §1 GET /api/project/recent */
export interface RecentProject {
  path: string
  name: string
  openedAt?: number
  exists?: boolean
}

/** API.md §1 GET /api/project/integrity (server sends snake_case) */
export interface IntegrityReport {
  orphan_objects: number
  orphan_tmp: number
  pending_journal: number
}

export interface PickResult {
  path: string
}

/** API.md §2 Entry */
export interface Entry {
  name: string
  relPath: string
  isDir: boolean
  size: number
  mtimeMs: number
  kind: AssetKind
  mime: string | null
  assetId: string | null
  versioned: boolean
  status: AssetStatus | null
  versionCount: number
  tags: string[]
}

/** API.md §2 GET /api/tree */
export interface TreeResponse {
  path: string
  entries: Entry[]
}

/** API.md §2 GET /api/list */
export interface ListResponse {
  path: string
  entries: Entry[]
}

/** API.md §2 GET /api/assets */
export interface AssetListResponse {
  assets: AssetBrief[]
  total?: number
}

/** API.md §4 VersionInfo (as embedded in AssetDetail.versions) */
export interface VersionInfo {
  id: string
  displayName: string
  note: string | null
  createdAt: number
  size: number
  mediaType: string | null
  objectHash: string | null
}

/** API.md §5 GET /api/version/:id */
export interface VersionDetail extends VersionInfo {
  assetId: string
  originalName?: string | null
  pinned?: boolean
}

/** API.md §4 Tag */
export interface Tag {
  id: string
  name: string
  /**
   * Display colour as `#RRGGBB`, or null for the theme default (API.md §7).
   * A display property only: never part of the tag's identity or matching.
   */
  color: string | null
  count?: number
}

/** API.md §7b per-asset failure inside a batch response. */
export interface BatchFailure {
  assetId: string
  /** Machine code from the single-asset endpoint, e.g. `not-found`. */
  code: string
  message: string
}

/**
 * API.md §7b batch response. Batch endpoints are not all-or-nothing: each item
 * runs on its own and every failure is reported, so callers must show `failed`.
 */
export interface BatchResult {
  ok: string[]
  failed: BatchFailure[]
}

/** API.md §7 PATCH /api/tags/:id — omitted fields are left untouched. */
export interface UpdateTagBody {
  name?: string
  /** null clears the colour back to the theme default. */
  color?: string | null
}

/** API.md §7b POST /api/batch/tags */
export interface BatchTagsBody {
  assetIds: string[]
  add?: string[]
  remove?: string[]
}

/** API.md §4 Relation endpoint */
/** §11b 关系网络图：节点是一个文件，版本是它的属性。 */
export interface GraphVersionRef {
  id: string
  displayName: string
}

export interface GraphNode {
  id: string
  name: string
  relPath: string
  kind: AssetKind
  versioned: boolean
  versions: GraphVersionRef[]
  tags: string[]
  /** 入边 + 出边总数，用于按连接度调整节点大小。 */
  degree: number
}

export interface GraphEdge {
  id: string
  sourceAssetId: string
  sourceVersionId: string | null
  targetAssetId: string
  targetVersionId: string | null
  label: string | null
  origin: RelationOrigin
}

export interface GraphView {
  nodes: GraphNode[]
  edges: GraphEdge[]
}

export interface RelationEndpoint {
  assetId: string
  assetName: string
  assetPath: string
  versionId: string | null
  versionName: string | null
  kind?: AssetKind | null
}

/** API.md §4 Relation */
export interface Relation {
  id: string
  label: string | null
  description: string | null
  origin: RelationOrigin
  source: RelationEndpoint
  target: RelationEndpoint
}

/** API.md §4 InlineRef */
export interface InlineRef extends Relation {
  occurrence: number
}

export interface RelationBundle<T> {
  out: T[]
  in: T[]
}

/** API.md §4 AssetDetail.baseline */
export interface Baseline {
  versionId: string
  displayName: string
  hash: string
}

/** API.md §4 RebindCandidate */
export interface RebindCandidate {
  id: string
  relPath: string
  reason: string
  evidence: string
}

/** API.md §4 GET /api/asset/:id */
export interface AssetDetail {
  id: string
  relPath: string
  name: string
  status: AssetStatus
  kind: AssetKind
  mime: string | null
  size: number
  mtimeMs: number
  contentHash: string | null
  versioned: boolean
  baseline: Baseline | null
  dirtyVsBaseline: boolean
  versions: VersionInfo[]
  tags: Tag[]
  relations: RelationBundle<Relation>
  inlineRefs: RelationBundle<InlineRef>
  rebindCandidates: RebindCandidate[]
  previewable: boolean
  editable: boolean
}

/** API.md §2 AssetBrief (search / recursive listing) */
export interface AssetBrief {
  id: string
  name: string
  relPath: string
  kind: AssetKind
  mime: string | null
  size: number
  mtimeMs: number
  status: AssetStatus
  versioned: boolean
  versionCount: number
  tags: string[]
}

/** API.md §2 GET /api/search */
export interface SearchResponse {
  assets: AssetBrief[]
  tags: Tag[]
}

/** API.md §9 GET /api/edit/:assetId */
export interface EditSession {
  content: string
  openedHash: string
  revision: number
  mediaType: string | null
}

/** API.md §9 409 conflict body */
export interface EditConflictCurrent {
  hash: string
  content: string
  revision: number
}

export interface EditSaveBody {
  content: string
  openedHash: string
  clientId: string
  force?: boolean
}

/** API.md §9 save response is unspecified beyond success; treat as partial revision info. */
export interface EditSaveResult {
  openedHash?: string
  revision?: number
  contentHash?: string
  [key: string]: unknown
}

/** API.md §9 GET /api/edit/sessions */
export interface EditSessionInfo {
  id: string
  assetId: string
  assetName?: string
  relPath?: string
  openedHash: string
  openedAt: number
  lastSeen: number
}

/** API.md §5 DELETE /api/version/:id 409 body */
export interface VersionDeleteRefs {
  relations: Relation[]
  inlineRefs: InlineRef[]
}

/** API.md §3 POST /api/fs/import 409 body */
export interface ImportConflictBody {
  code?: string
  message?: string
  conflict: string[]
}

/** API.md §5 restore body */
export type RestoreOnDirty = 'save-current' | 'overwrite' | 'cancel'

export interface RestoreBody {
  onDirty: RestoreOnDirty
  expectedHash?: string
}

/** API.md §6 create relation */
export interface RelationEndpointInput {
  assetId: string
  versionId?: string | null
}

export interface CreateRelationBody {
  source: RelationEndpointInput
  target: RelationEndpointInput
  label?: string | null
  description?: string | null
}

export interface UpdateRelationBody {
  label?: string | null
  description?: string | null
  target?: RelationEndpointInput
}

/** API.md §10 inline resolve */
export interface InlineResolveResult {
  refs: Array<{
    assetId: string | null
    versionId: string | null
    name: string | null
    path: string | null
    resolved: boolean
    occurrence?: number
  }>
}

/** API.md §11 SSE */
export type LinkerEventType = 'fs-changed' | 'project-changed' | 'edit-conflict'

export interface LinkerEvent {
  type: LinkerEventType
  payload: unknown
}

/** Union of the error body shape documented in API.md §0. */
export interface ApiErrorBody {
  code: string
  message: string
}

export interface ListParams {
  path: string
  sort?: SortKey
  order?: SortOrder
  tag?: string | null
  q?: string | null
  status?: AssetStatus | null
}

export interface AssetQueryParams {
  path?: string | null
  tag?: string | null
  q?: string | null
  status?: AssetStatus | null
  limit?: number
  offset?: number
}
