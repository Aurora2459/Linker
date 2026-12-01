//! 对外 DTO。字段与 docs/API.md 一一对应；内部行结构与 DTO 分离，避免 schema 变化外泄。

use serde::{Deserialize, Serialize};

// ---------- 项目 ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub root: String,
    pub format_version: i64,
    pub read_only: bool,
    pub asset_count: i64,
    pub missing_count: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatusResp {
    pub running: bool,
    pub version: String,
    pub port: u16,
    pub project: Option<ProjectInfo>,
}

#[derive(Debug, Deserialize)]
pub struct OpenProjectReq {
    pub path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickResp {
    pub path: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentProject {
    pub path: String,
    pub name: String,
    pub opened_at: i64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntegrityResp {
    pub orphan_objects: Vec<String>,
    pub orphan_tmp: Vec<String>,
    pub pending_journal: Vec<String>,
    /// 该对象是否被任何版本引用的检查结果（orphan 仅表示未被引用）
    pub orphan_count: usize,
}

// ---------- 树与列表 ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size: i64,
    pub mtime_ms: i64,
    pub kind: String,
    pub mime: Option<String>,
    pub asset_id: Option<String>,
    pub versioned: bool,
    pub status: Option<String>,
    pub version_count: i64,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TreeResp {
    pub path: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetBrief {
    pub id: String,
    pub rel_path: String,
    pub name: String,
    pub kind: String,
    pub size: i64,
    pub mtime_ms: i64,
    pub status: String,
    pub versioned: bool,
    pub version_count: i64,
    pub tags: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResp {
    pub assets: Vec<AssetBrief>,
    pub tags: Vec<TagCount>,
}

// ---------- 资产详情 ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionDto {
    pub id: String,
    pub display_name: String,
    pub note: Option<String>,
    pub created_at: i64,
    pub size: i64,
    pub media_type: Option<String>,
    pub object_hash: String,
    pub original_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TagCount {
    pub id: String,
    pub name: String,
    /// #RRGGBB；None 表示使用主题默认色
    pub color: Option<String>,
    pub count: i64,
}

/// 关系网络图中一条边的原始数据（不含展示用名称）。
#[derive(Debug, Clone)]
pub struct GraphEdge {
    pub id: String,
    pub source_asset_id: String,
    pub source_version_id: Option<String>,
    pub target_asset_id: String,
    pub target_version_id: Option<String>,
    pub label: Option<String>,
    pub origin: String,
}

/// 图中的一个节点（一个文件）。版本是节点的属性而非独立节点：
/// 关系可以指向某个具体版本，但可视化时仍是"这个文件"。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphNode {
    pub id: String,
    pub name: String,
    pub rel_path: String,
    pub kind: String,
    pub versioned: bool,
    /// 该文件的版本列表（含 id 与显示名），供节点上选择版本。
    pub versions: Vec<GraphVersion>,
    pub tags: Vec<String>,
    /// 入边 + 出边总数，用于按连接度调整节点大小。
    pub degree: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphVersion {
    pub id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphEdgeDto {
    pub id: String,
    pub source_asset_id: String,
    pub source_version_id: Option<String>,
    pub target_asset_id: String,
    pub target_version_id: Option<String>,
    pub label: Option<String>,
    pub origin: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphView {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdgeDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub asset_id: String,
    pub asset_name: String,
    pub asset_path: String,
    pub version_id: Option<String>,
    pub version_name: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationDto {
    pub id: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub origin: String,
    pub source: Endpoint,
    pub target: Endpoint,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineRefDto {
    pub id: String,
    pub origin: String,
    pub occurrence: i64,
    pub source: Endpoint,
    pub target: Endpoint,
    /// 目标是否可解析（缺失时 UI 显示占位）
    pub resolvable: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RebindCandidate {
    pub id: String,
    pub rel_path: String,
    pub reason: String,
    pub evidence: Option<String>,
}

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Baseline {
    pub version_id: String,
    pub display_name: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RelationsView {
    pub r#out: Vec<RelationDto>,
    pub r#in: Vec<RelationDto>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineView {
    pub r#out: Vec<InlineRefDto>,
    pub r#in: Vec<InlineRefDto>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetDetail {
    pub id: String,
    pub rel_path: String,
    pub name: String,
    pub status: String,
    pub kind: String,
    pub mime: Option<String>,
    pub size: i64,
    pub mtime_ms: i64,
    pub content_hash: Option<String>,
    pub versioned: bool,
    pub baseline: Option<Baseline>,
    pub dirty_vs_baseline: bool,
    pub versions: Vec<VersionDto>,
    pub tags: Vec<TagCount>,
    pub relations: RelationsView,
    pub inline_refs: InlineView,
    pub rebind_candidates: Vec<RebindCandidate>,
    pub previewable: bool,
    pub editable: bool,
}

// ---------- 版本操作 ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateVersionReq {
    pub display_name: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionFromFileReq {
    pub source_path: String,
    pub display_name: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchVersionReq {
    pub display_name: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReq {
    /// save-current | overwrite | cancel
    pub on_dirty: String,
    pub expected_hash: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreResp {
    pub restored_from: String,
    pub new_hash: String,
    pub saved_current_version: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteVersionConflict {
    pub relations: Vec<RelationDto>,
    pub inline_refs: Vec<InlineRefDto>,
    pub message: String,
}

// ---------- 关联 ----------

#[derive(Debug, Clone, Deserialize)]
pub struct EndpointReq {
    #[serde(rename = "assetId")]
    pub asset_id: String,
    #[serde(rename = "versionId")]
    pub version_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRelationReq {
    pub source: EndpointReq,
    pub target: EndpointReq,
    pub label: Option<String>,
    pub description: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchRelationReq {
    pub label: Option<String>,
    pub description: Option<String>,
    pub target: Option<EndpointReq>,
}

// ---------- 标签 ----------

#[derive(Debug, Deserialize)]
pub struct TagReq {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct SetTagsReq {
    pub tags: Vec<String>,
}

/// PATCH /api/tags/:id。
///
/// 语义：字段缺省 = 不改；color 为 null 或空串 = 清空颜色。
/// 直接用 Option<Option<String>> 无法区分“缺省”与“显式 null”（serde 都把两者解析成 None），
/// 所以 color 配上 double_option：缺省 -> None，null -> Some(None)，有值 -> Some(Some(v))。
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchTagReq {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, deserialize_with = "double_option")]
    pub color: Option<Option<String>>,
}

/// serde 辅助：把 JSON null 解析成 Some(None)，与字段缺省的 None 区分开。
pub fn double_option<'de, D, T>(de: D) -> std::result::Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

// ---------- 批量操作 ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchIdsReq {
    #[serde(default)]
    pub asset_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchTagsReq {
    #[serde(default)]
    pub asset_ids: Vec<String>,
    #[serde(default)]
    pub add: Vec<String>,
    #[serde(default)]
    pub remove: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchFailure {
    pub asset_id: String,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchResp {
    pub ok: Vec<String>,
    pub failed: Vec<BatchFailure>,
}

// ---------- 文件操作 ----------

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MkdirReq {
    pub path: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameReq {
    pub path: String,
    pub new_name: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveReq {
    pub path: String,
    pub dest_dir: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteReq {
    pub paths: Vec<String>,
    #[serde(default)]
    pub to_trash: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathOrAssetReq {
    pub asset_id: Option<String>,
    pub path: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResp {
    pub deleted: usize,
    pub to_trash: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConflictResp {
    pub code: &'static str,
    pub message: String,
    pub conflict: Vec<String>,
}

// ---------- 编辑 ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditOpenResp {
    pub content: String,
    pub opened_hash: String,
    pub revision: i64,
    pub media_type: String,
    pub asset_id: String,
    pub rel_path: String,
    pub client_id: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSaveReq {
    pub content: String,
    pub opened_hash: String,
    pub client_id: String,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSaveResp {
    pub hash: String,
    pub revision: i64,
    pub inline_refs: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditConflictBody {
    pub code: &'static str,
    pub message: String,
    pub current: CurrentFile,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentFile {
    pub hash: String,
    pub content: String,
    pub revision: i64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeartbeatReq {
    pub client_id: String,
    #[serde(default)]
    pub dirty: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSessionDto {
    pub asset_id: String,
    pub rel_path: String,
    pub name: String,
    pub dirty: bool,
    pub opened_at: i64,
    pub last_seen: i64,
}

// ---------- 正文引用 ----------

#[derive(Debug, Deserialize)]
pub struct ResolveInlineReq {
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InlineItem {
    pub asset_id: Option<String>,
    pub version_id: Option<String>,
    pub name: String,
    pub rel_path: String,
    pub is_image: bool,
    pub occurrence: i64,
    pub resolvable: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveInlineResp {
    pub items: Vec<InlineItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbWarmReq {
    pub asset_ids: Vec<String>,
}
