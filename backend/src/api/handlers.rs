//! 所有 HTTP 处理函数。业务规则在此串联，底层细节委托给 project/meta/version 模块。

use crate::api::security;
use crate::api::{blocking, files, AppState};
use crate::error::{AppError, Result};
use crate::meta::inline;
use crate::meta::repo::{norm_path, AssetRow};
use crate::model::*;
use crate::paths::ProjectRoot;
use crate::project::Project;
use crate::version::objects::{mtime_ms, ObjectStore};
use crate::version::service as vsvc;
use axum::{
    body::Body,
    extract::{Multipart, Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub const EDIT_MAX_BYTES: u64 = 32 * 1024 * 1024;
pub const UPLOAD_MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

// ================= 健康与认证 =================

pub async fn health(State(st): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true, "version": st.version }))
}

#[derive(Deserialize)]
pub struct SessionQuery {
    pub t: String,
}

/// 用一次性 token 换取会话 cookie，然后跳回根路径。
pub async fn auth_session(
    State(st): State<Arc<AppState>>,
    Query(q): Query<SessionQuery>,
) -> Result<Response> {
    if !st.auth.check_token(&q.t) {
        return Err(AppError::Unauthorized("会话令牌无效".into()));
    }
    let cookie = security::session_cookie(&st.auth.token, st.port);
    let mut resp = Response::new(Body::from(""));
    *resp.status_mut() = StatusCode::FOUND;
    let h = resp.headers_mut();
    h.insert(header::LOCATION, "/".parse().unwrap());
    h.insert(
        header::SET_COOKIE,
        cookie
            .parse()
            .map_err(|_| AppError::internal("cookie 生成失败"))?,
    );
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    Ok(resp)
}

// ================= 状态与项目 =================

pub async fn status(State(st): State<Arc<AppState>>) -> Result<Json<StatusResp>> {
    let project = match st.project_opt() {
        Some(p) => Some(blocking(move || p.info()).await?),
        None => None,
    };
    Ok(Json(StatusResp {
        running: true,
        version: st.version.clone(),
        port: st.port,
        project,
    }))
}

pub async fn project_info(State(st): State<Arc<AppState>>) -> Result<Json<Option<ProjectInfo>>> {
    match st.project_opt() {
        Some(p) => Ok(Json(Some(blocking(move || p.info()).await?))),
        None => Ok(Json(None)),
    }
}

/// 打开项目。路径来自桌面窗口的目录对话框或最近项目列表（均已由用户授权）。
pub async fn project_open(
    State(st): State<Arc<AppState>>,
    Json(req): Json<OpenProjectReq>,
) -> Result<Json<ProjectInfo>> {
    let path = PathBuf::from(&req.path);
    if !path.is_absolute() {
        return Err(AppError::bad("项目路径必须是绝对路径"));
    }
    // 同一实例只允许一个活动项目：先关闭旧的
    st.set_project(None);

    let p = blocking(move || {
        let p = Project::open(&path)?;
        // 启动重扫（含关闭期间的变化）
        let scanned = p.scan_files()?;
        let report = p.reconcile(&scanned)?;
        tracing::info!(
            added = report.added,
            moved = report.moved,
            updated = report.updated,
            missing = report.missing,
            "项目扫描完成"
        );
        Ok(Arc::new(p))
    })
    .await?;

    let info = blocking({
        let p = p.clone();
        move || p.info()
    })
    .await?;
    // 记录到最近项目；写失败只影响便利性，不该让已经成功的打开操作失败。
    if let Err(e) = crate::config::remember_project(&info.root, &info.name) {
        tracing::warn!(error = %e, "记录最近项目失败");
    }
    st.set_project(Some(p));
    Ok(Json(info))
}

pub async fn project_pick(State(st): State<Arc<AppState>>) -> Result<Json<PickResp>> {
    let ui = st.ui.clone();
    let picked = blocking(move || ui.pick_directory()).await?;
    Ok(Json(PickResp {
        path: picked.map(|p| p.to_string_lossy().to_string()),
    }))
}

pub async fn project_close(State(st): State<Arc<AppState>>) -> Result<Json<serde_json::Value>> {
    blocking({
        let st = st.clone();
        move || {
            if let Some(p) = st.project_opt() {
                let dirty = p.db.dirty_edit_count()?;
                if dirty > 0 {
                    return Err(AppError::conflict(format!(
                        "仍有 {dirty} 个文件处于未保存编辑状态，请先保存或关闭"
                    )));
                }
            }
            st.set_project(None);
            Ok(serde_json::json!({ "closed": true }))
        }
    })
    .await
    .map(Json)
}

pub async fn project_recent(State(_st): State<Arc<AppState>>) -> Result<Json<Vec<RecentProject>>> {
    Ok(Json(crate::config::recent_projects()))
}

pub async fn project_integrity(State(st): State<Arc<AppState>>) -> Result<Json<IntegrityResp>> {
    let p = st.project()?;
    Ok(Json(blocking(move || p.integrity()).await?))
}

pub async fn project_integrity_cleanup(
    State(st): State<Arc<AppState>>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    let n = blocking(move || {
        p.assert_writable()?;
        p.objects.cleanup_tmp()
    })
    .await?;
    Ok(Json(serde_json::json!({ "removedTmp": n })))
}

// ================= 树与列表 =================

#[derive(Deserialize)]
pub struct PathQuery {
    #[serde(default)]
    pub path: String,
}

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sort: String,
    #[serde(default)]
    pub order: String,
    pub tag: Option<String>,
    pub q: Option<String>,
    pub status: Option<String>,
}

pub fn classify(name: &str, mime: Option<&str>) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if let Some(m) = mime {
        if m.starts_with("image/") {
            return "image";
        }
        if m.starts_with("video/") {
            return "video";
        }
        if m.starts_with("audio/") {
            return "audio";
        }
        if m == "text/markdown" {
            return "markdown";
        }
        if m.starts_with("text/") {
            return "text";
        }
    }
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "avif" | "svg" | "ico" => "image",
        "mp4" | "webm" | "mkv" | "mov" | "avi" => "video",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" => "audio",
        "md" | "markdown" => "markdown",
        "txt" | "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" | "log" | "csv" | "rs"
        | "js" | "ts" | "css" | "html" | "xml" | "py" | "sh" => "text",
        _ => "other",
    }
}

fn mime_of(name: &str) -> Option<String> {
    mime_guess::from_path(name)
        .first()
        .map(|m| m.essence_str().to_string())
}

/// 构造 Entry：合并磁盘事实与元数据事实。
///
/// 磁盘上出现了数据库还不知道的文件时，先就地登记再继续——否则该条目没有
/// assetId，前端既不能打开它，选中它也没有属性可显示。文件监听会推送变更，
/// 但监听会丢事件、也会在软件关闭期间完全不起作用，所以列表请求本身必须兜底。
fn build_entries(
    p: &Project,
    dir_rel: &str,
    disk: Vec<crate::project::DirEntry>,
    sort: &str,
    order: &str,
) -> Result<Vec<Entry>> {
    let mut assets = p.db.list_assets_under(dir_rel)?;
    let known: std::collections::HashSet<String> =
        assets.iter().map(|a| crate::meta::repo::norm_path(&a.rel_path)).collect();
    // 只登记本层缺失的文件，且只用已给出的目录事实，不再全项目重扫。
    let missing: Vec<&crate::project::DirEntry> = disk
        .iter()
        .filter(|d| !d.is_dir && !known.contains(&crate::meta::repo::norm_path(&d.rel_path)))
        .collect();
    if !missing.is_empty() {
        for d in &missing {
            if let Ok(row) = p.register_file(&d.rel_path) {
                assets.push(row);
            }
        }
    }
    let tags = p.db.tags_map()?;
    let mut by_path: HashMap<String, AssetRow> = HashMap::new();
    for a in assets {
        by_path.insert(norm_path(&a.rel_path), a);
    }
    let mut out = Vec::with_capacity(disk.len());
    for d in disk {
        let mime = if d.is_dir {
            None
        } else {
            mime_of(&d.name)
        };
        let kind = if d.is_dir {
            "dir"
        } else {
            classify(&d.name, mime.as_deref())
        };
        let a = by_path.get(&norm_path(&d.rel_path));
        let (asset_id, versioned, status, version_count) = match a {
            Some(row) => {
                let vc = p.db.list_versions(&row.id).map(|v| v.len()).unwrap_or(0);
                (
                    Some(row.id.clone()),
                    row.versioned,
                    Some(row.status.clone()),
                    vc as i64,
                )
            }
            None => (None, false, None, 0),
        };
        let tag_list = a.and_then(|row| tags.get(&row.id)).cloned().unwrap_or_default();
        out.push(Entry {
            name: d.name,
            rel_path: d.rel_path,
            is_dir: d.is_dir,
            size: d.size,
            mtime_ms: d.mtime_ms,
            kind: kind.to_string(),
            mime,
            asset_id,
            versioned,
            status,
            version_count,
            tags: tag_list,
        });
    }
    sort_entries(&mut out, sort, order);
    Ok(out)
}

fn sort_entries(v: &mut [Entry], sort: &str, order: &str) {
    v.sort_by(|a, b| {
        // 目录恒在前
        b.is_dir.cmp(&a.is_dir).then_with(|| {
            let r = match sort {
                "mtime" => a.mtime_ms.cmp(&b.mtime_ms),
                "size" => a.size.cmp(&b.size),
                _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            };
            if order == "desc" {
                r.reverse()
            } else {
                r
            }
        })
    });
}

pub async fn tree(
    State(st): State<Arc<AppState>>,
    Query(q): Query<PathQuery>,
) -> Result<Json<TreeResp>> {
    let p = st.project()?;
    let dir = ProjectRoot::normalize_rel(&q.path)?;
    let resp = blocking(move || {
        let disk = p.list_dir(&dir)?;
        let entries = build_entries(&p, &dir, disk, "name", "asc")?;
        Ok(TreeResp { path: dir, entries })
    })
    .await?;
    Ok(Json(resp))
}

pub async fn list(
    State(st): State<Arc<AppState>>,
    Query(q): Query<ListQuery>,
) -> Result<Json<TreeResp>> {
    let p = st.project()?;
    let dir = ProjectRoot::normalize_rel(&q.path)?;
    let resp = blocking(move || {
        let disk = p.list_dir(&dir)?;
        let mut entries = build_entries(&p, &dir, disk, &q.sort, &q.order)?;
        if let Some(tag) = &q.tag {
            if !tag.is_empty() {
                entries.retain(|e| e.tags.iter().any(|t| t == tag));
            }
        }
        if let Some(st_) = &q.status {
            if !st_.is_empty() {
                entries.retain(|e| e.status.as_deref() == Some(st_.as_str()));
            }
        }
        if let Some(kw) = &q.q {
            let kw = kw.to_lowercase();
            if !kw.is_empty() {
                entries.retain(|e| {
                    e.name.to_lowercase().contains(&kw)
                        || e.tags.iter().any(|t| t.to_lowercase().contains(&kw))
                });
            }
        }
        Ok(TreeResp { path: dir, entries })
    })
    .await?;
    Ok(Json(resp))
}

#[derive(Deserialize)]
pub struct AssetsQuery {
    pub path: Option<String>,
    pub tag: Option<String>,
    pub q: Option<String>,
    pub status: Option<String>,
    pub limit: Option<usize>,
    #[serde(default)]
    pub offset: usize,
}

pub async fn assets(
    State(st): State<Arc<AppState>>,
    Query(q): Query<AssetsQuery>,
) -> Result<Json<Vec<AssetBrief>>> {
    let p = st.project()?;
    let resp = blocking(move || {
        let mut rows = p.db.list_assets()?;
        if let Some(dir) = &q.path {
            if !dir.is_empty() {
                let prefix = format!("{}/", norm_path(dir));
                rows.retain(|a| norm_path(&a.rel_path).starts_with(&prefix));
            }
        }
        let tags = p.db.tags_map()?;
        if let Some(tag) = &q.tag {
            if !tag.is_empty() {
                rows.retain(|a| {
                    tags.get(&a.id)
                        .map(|t| t.iter().any(|x| x == tag))
                        .unwrap_or(false)
                });
            }
        }
        if let Some(s) = &q.status {
            if !s.is_empty() {
                rows.retain(|a| &a.status == s);
            }
        }
        if let Some(kw) = &q.q {
            let kw = kw.to_lowercase();
            if !kw.is_empty() {
                rows.retain(|a| {
                    a.rel_path.to_lowercase().contains(&kw)
                        || tags
                            .get(&a.id)
                            .map(|t| t.iter().any(|x| x.to_lowercase().contains(&kw)))
                            .unwrap_or(false)
                });
            }
        }
        let total = rows.len();
        let limit = q.limit.unwrap_or(500).min(2000);
        let rows: Vec<_> = rows.into_iter().skip(q.offset).take(limit).collect();
        let mut out = Vec::with_capacity(rows.len());
        for a in rows {
            let vc = p.db.list_versions(&a.id).map(|v| v.len()).unwrap_or(0) as i64;
            out.push(AssetBrief {
                id: a.id.clone(),
                name: a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string(),
                kind: classify(&a.rel_path, mime_of(&a.rel_path).as_deref()).to_string(),
                rel_path: a.rel_path.clone(),
                size: a.size,
                mtime_ms: a.mtime_ms,
                status: a.status.clone(),
                versioned: a.versioned,
                version_count: vc,
                tags: tags.get(&a.id).cloned().unwrap_or_default(),
            });
        }
        let _ = total;
        Ok(out)
    })
    .await?;
    Ok(Json(resp))
}

pub async fn search(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<SearchResp>> {
    let p = st.project()?;
    let kw = q.get("q").cloned().unwrap_or_default().to_lowercase();
    let resp = blocking(move || {
        let tags_all = p.db.list_tags()?;
        if kw.is_empty() {
            return Ok(SearchResp {
                assets: Vec::new(),
                tags: tags_all,
            });
        }
        let rows = p.db.list_assets()?;
        let tags = p.db.tags_map()?;
        let mut out = Vec::new();
        for a in rows {
            let tag_hit = tags
                .get(&a.id)
                .map(|t| t.iter().any(|x| x.to_lowercase().contains(&kw)))
                .unwrap_or(false);
            if !a.rel_path.to_lowercase().contains(&kw) && !tag_hit {
                continue;
            }
            let vc = p.db.list_versions(&a.id).map(|v| v.len()).unwrap_or(0) as i64;
            out.push(AssetBrief {
                id: a.id.clone(),
                name: a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string(),
                kind: classify(&a.rel_path, mime_of(&a.rel_path).as_deref()).to_string(),
                rel_path: a.rel_path.clone(),
                size: a.size,
                mtime_ms: a.mtime_ms,
                status: a.status.clone(),
                versioned: a.versioned,
                version_count: vc,
                tags: tags.get(&a.id).cloned().unwrap_or_default(),
            });
            if out.len() >= 200 {
                break;
            }
        }
        let tags: Vec<TagCount> = tags_all
            .into_iter()
            .filter(|t| t.name.to_lowercase().contains(&kw))
            .collect();
        Ok(SearchResp {
            assets: out,
            tags,
        })
    })
    .await?;
    Ok(Json(resp))
}

// ================= 资产详情 =================

pub async fn asset_detail(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<AssetDetail>> {
    let p = st.project()?;
    let detail = blocking(move || build_detail(&p, &id, None)).await?;
    Ok(Json(detail))
}

pub fn build_detail(p: &Project, asset_id: &str, version_id: Option<&str>) -> Result<AssetDetail> {
    let a = p.db.get_asset(asset_id)?;
    let versions = p.db.list_versions(asset_id)?;
    let tags = p.db.tags_for_asset(asset_id)?;
    let relations = p.db.relations_for(asset_id, version_id)?;
    let inline_refs = p.db.inline_refs_for(asset_id, version_id)?;
    let rebind = p.db.rebind_candidates(asset_id)?;
    let name = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string();
    let mime = mime_of(&name);
    let kind = classify(&name, mime.as_deref()).to_string();

    let baseline = match (&a.baseline_version_id, &a.baseline_hash) {
        (Some(vid), Some(h)) => versions
            .iter()
            .find(|v| &v.id == vid)
            .map(|v| Baseline {
                version_id: v.id.clone(),
                display_name: v.display_name.clone(),
                hash: h.clone(),
            }),
        _ => None,
    };
    let dirty = match (&a.baseline_hash, &a.content_hash) {
        (Some(b), Some(c)) => b != c,
        (None, Some(_)) => a.versioned,
        _ => false,
    };
    let editable = matches!(kind.as_str(), "markdown" | "text");
    Ok(AssetDetail {
        id: a.id,
        rel_path: a.rel_path,
        name,
        status: a.status,
        kind: kind.clone(),
        mime,
        size: a.size,
        mtime_ms: a.mtime_ms,
        content_hash: a.content_hash,
        versioned: a.versioned,
        baseline,
        dirty_vs_baseline: dirty,
        versions: versions.iter().map(vsvc::to_dto).collect(),
        tags,
        relations,
        inline_refs,
        rebind_candidates: rebind,
        previewable: matches!(kind.as_str(), "image" | "video" | "audio" | "markdown" | "text"),
        editable,
    })
}

// ================= 文件操作 =================

/// 与文件系统变化后的增量协调（移动/重命名后保持身份）
fn relink_after_fs_change(p: &Project, old_rel: &str, new_rel: &str) -> Result<()> {
    if let Some(a) = p.db.find_asset_by_path(old_rel)? {
        if p.db.find_asset_by_path(new_rel)?.is_none() {
            p.db.update_asset_path(&a.id, new_rel)?;
            p.db.set_asset_status(&a.id, "present")?;
        }
    }
    Ok(())
}

pub async fn fs_mkdir(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MkdirReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        let rel = ProjectRoot::normalize_rel(&req.path)?;
        if rel.is_empty() {
            return Err(AppError::bad("目录名不能为空"));
        }
        let abs = p.root.resolve(&rel, false)?;
        if abs.exists() {
            return Err(AppError::conflict("同名目录已存在"));
        }
        std::fs::create_dir(&abs)?;
        Ok(serde_json::json!({ "path": rel }))
    })
    .await
    .map(Json)
}

pub async fn fs_rename(
    State(st): State<Arc<AppState>>,
    Json(req): Json<RenameReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        let rel = ProjectRoot::normalize_rel(&req.path)?;
        if rel.is_empty() {
            return Err(AppError::bad("不能重命名项目根"));
        }
        let new_name = req.new_name.trim();
        if new_name.is_empty() || new_name.contains('/') || new_name.contains('\\') {
            return Err(AppError::bad("新名称不合法"));
        }
        let parent = rel.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default();
        let new_rel = if parent.is_empty() {
            new_name.to_string()
        } else {
            format!("{parent}/{new_name}")
        };
        let new_rel = ProjectRoot::normalize_rel(&new_rel)?;
        let src = p.root.resolve(&rel, true)?;
        let dst = p.root.resolve(&new_rel, false)?;
        if dst.exists() {
            // 大小写不敏感文件系统上「只改大小写」是合法操作
            if norm_path(&src.to_string_lossy()) != norm_path(&dst.to_string_lossy()) {
                return Err(AppError::conflict("同名文件已存在，未执行重命名"));
            }
        }
        std::fs::rename(&src, &dst)?;
        relink_after_fs_change(&p, &rel, &new_rel)?;
        Ok(serde_json::json!({ "path": new_rel }))
    })
    .await
    .map(Json)
}

pub async fn fs_move(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MoveReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        let rel = ProjectRoot::normalize_rel(&req.path)?;
        let dest_dir = ProjectRoot::normalize_rel(&req.dest_dir)?;
        if rel.is_empty() {
            return Err(AppError::bad("不能移动项目根"));
        }
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let new_rel = if dest_dir.is_empty() {
            name
        } else {
            format!("{dest_dir}/{name}")
        };
        if new_rel == rel {
            return Ok(serde_json::json!({ "path": rel }));
        }
        let src = p.root.resolve(&rel, true)?;
        let dst = p.root.resolve(&new_rel, false)?;
        if dst.exists() {
            return Err(AppError::conflict("目标目录已有同名项，未执行移动"));
        }
        // 同卷：直接 rename；跨卷：rename 会失败，退化为复制-校验-删除
        match std::fs::rename(&src, &dst) {
            Ok(()) => {}
            Err(_) => {
                let md = std::fs::metadata(&src)?;
                if md.is_dir() {
                    return Err(AppError::unsupported(
                        "暂不支持跨卷移动目录，请使用系统文件管理器",
                    ));
                }
                let src_hash = ObjectStore::hash_file(&src)?.0;
                std::fs::copy(&src, &dst)?;
                let dst_hash = ObjectStore::hash_file(&dst)?.0;
                if src_hash != dst_hash {
                    let _ = std::fs::remove_file(&dst);
                    return Err(AppError::internal("跨卷复制校验失败，已保留源文件"));
                }
                std::fs::remove_file(&src)?;
            }
        }
        // 目录移动时迁移其下所有资产路径
        let prefix = format!("{rel}/");
        for a in p.db.list_assets()? {
            if a.rel_path.starts_with(&prefix) {
                let suffix = &a.rel_path[rel.len()..];
                let nr = format!("{new_rel}{suffix}");
                p.db.update_asset_path(&a.id, &nr)?;
            }
        }
        relink_after_fs_change(&p, &rel, &new_rel)?;
        Ok(serde_json::json!({ "path": new_rel }))
    })
    .await
    .map(Json)
}

/// 复制文件或目录到目标目录。
///
/// 与移动的关键差别：源不动，副本以**新身份**登记——身份规则禁止按内容
/// 自动合并（BEHAVIOR §1），所以副本不会继承源的历史版本、标签或关联。
/// 目标已存在同名项时返回 409，绝不静默覆盖。
pub async fn fs_copy(
    State(st): State<Arc<AppState>>,
    Json(req): Json<MoveReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        let rel = ProjectRoot::normalize_rel(&req.path)?;
        let dest_dir = ProjectRoot::normalize_rel(&req.dest_dir)?;
        if rel.is_empty() {
            return Err(AppError::bad("不能复制项目根"));
        }
        let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let new_rel = if dest_dir.is_empty() {
            name
        } else {
            format!("{dest_dir}/{name}")
        };
        if new_rel == rel {
            return Err(AppError::bad("源与目标相同，无需复制"));
        }
        let src = p.root.resolve(&rel, true)?;
        let dst = p.root.resolve(&new_rel, false)?;
        if dst.exists() {
            return Err(AppError::conflict("目标目录已有同名项，未执行复制"));
        }

        let md = std::fs::metadata(&src)?;
        if md.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
            // 校验字节一致，避免半截副本进入元数据
            let a = ObjectStore::hash_file(&src)?.0;
            let b = ObjectStore::hash_file(&dst)?.0;
            if a != b {
                let _ = std::fs::remove_file(&dst);
                return Err(AppError::internal("复制校验失败，未写入记录"));
            }
        }

        // 副本是独立的新文件：逐个登记身份（不搬用源的历史与关系）。
        let mut added = 0usize;
        let scanned = p.scan_files()?;
        let prefix = format!("{new_rel}/");
        for f in &scanned {
            let in_new_tree = f.rel_path == new_rel || f.rel_path.starts_with(&prefix);
            if in_new_tree && p.db.find_asset_by_path(&f.rel_path)?.is_none() {
                p.register_file(&f.rel_path)?;
                added += 1;
            }
        }
        tracing::info!(from = %rel, to = %new_rel, added, "复制完成");
        Ok(serde_json::json!({ "path": new_rel, "registered": added }))
    })
    .await
    .map(Json)
}

/// 递归复制目录。目标必须不存在，避免与已有内容混合。
fn copy_tree(src: &std::path::Path, dst: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

pub async fn fs_delete(
    State(st): State<Arc<AppState>>,
    Json(req): Json<DeleteReq>,
) -> Result<Response> {
    let p = st.project()?;
    if req.paths.is_empty() {
        return Err(AppError::bad("未指定要删除的路径"));
    }
    let res = blocking(move || {
        p.assert_writable()?;
        let mut abs_paths = Vec::new();
        for rel in &req.paths {
            let r = ProjectRoot::normalize_rel(rel)?;
            if r.is_empty() {
                return Err(AppError::bad("不能删除项目根目录"));
            }
            abs_paths.push((r.clone(), p.root.resolve(&r, true)?));
        }
        if req.to_trash {
            // 优先系统回收站；失败时明确报错，不静默转永久删除
            for (_, abs) in &abs_paths {
                trash::delete(abs).map_err(|e| {
                    AppError::unsupported(format!(
                        "系统回收站不可用（{e}），已取消删除以免永久丢失数据"
                    ))
                })?;
            }
        } else {
            for (_, abs) in &abs_paths {
                if abs.is_dir() {
                    std::fs::remove_dir_all(abs)?;
                } else {
                    std::fs::remove_file(abs)?;
                }
            }
        }
        // 保留身份记录并标记缺失（BEHAVIOR：外部删除不自动清除版本/关系）
        for (rel, _) in &abs_paths {
            if let Some(a) = p.db.find_asset_by_path(rel)? {
                p.db.set_asset_status(&a.id, "missing")?;
            }
        }
        Ok(DeleteResp {
            deleted: abs_paths.len(),
            to_trash: req.to_trash,
        })
    })
    .await?;
    Ok(Json(res).into_response())
}

pub async fn fs_open_external(
    State(st): State<Arc<AppState>>,
    Json(req): Json<PathOrAssetReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    let rel = resolve_req_path(&p, &req)?;
    let abs = p.root.resolve(&rel, true)?;
    // 防御：文件可能已被外部删除
    if !abs.exists() {
        return Err(AppError::not_found("文件已不存在"));
    }
    let ui = st.ui.clone();
    blocking(move || ui.open_external(&abs)).await?;
    Ok(Json(serde_json::json!({ "opened": true })))
}

pub async fn fs_reveal(
    State(st): State<Arc<AppState>>,
    Json(req): Json<PathOrAssetReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    let rel = resolve_req_path(&p, &req)?;
    let abs = p.root.resolve(&rel, true)?;
    let ui = st.ui.clone();
    blocking(move || ui.reveal(&abs)).await?;
    Ok(Json(serde_json::json!({ "revealed": true })))
}

fn resolve_req_path(p: &Project, req: &PathOrAssetReq) -> Result<String> {
    if let Some(id) = &req.asset_id {
        let a = p.db.get_asset(id)?;
        return Ok(a.rel_path);
    }
    match &req.path {
        Some(pth) => ProjectRoot::normalize_rel(pth),
        None => Err(AppError::bad("需要提供 assetId 或 path")),
    }
}

pub async fn fs_rescan(State(st): State<Arc<AppState>>) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    let report = blocking(move || {
        let scanned = p.scan_files()?;
        p.reconcile(&scanned)
    })
    .await?;
    Ok(Json(serde_json::json!(report)))
}

// ================= 导入（multipart） =================

/// 上传期间暂存到 `.linker/tmp` 的文件；离开作用域即清理，绝不残留。
struct TmpCleanup(Vec<PathBuf>);

impl TmpCleanup {
    fn disarm(&mut self) {
        self.0.clear();
    }
}

impl Drop for TmpCleanup {
    fn drop(&mut self) {
        for t in &self.0 {
            let _ = std::fs::remove_file(t);
        }
    }
}

struct StagedUpload {
    /// 已校验的纯文件名（不含目录部分）
    name: String,
    tmp: PathBuf,
}

enum ImportOutcome {
    Done(Vec<Entry>),
    /// 同名冲突：按 API.md §3 返回 409 + `{conflict:[name]}`
    Conflict(Vec<String>),
}

/// 只取文件名部分并做与项目内路径相同的段校验（拒绝 `..`、保留名、非法字符）。
fn sanitize_upload_name(raw: &str) -> Result<String> {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(raw)
        .trim()
        .to_string();
    if base.is_empty() {
        return Err(AppError::bad("上传文件名不能为空"));
    }
    let norm = ProjectRoot::normalize_rel(&base)?;
    if norm.is_empty() || norm.contains('/') {
        return Err(AppError::bad(format!("上传文件名不合法: {raw}")));
    }
    Ok(norm)
}

/// `POST /api/fs/import`：multipart 字段 `file`（可多个）+ `dir`（目标目录，相对路径）。
///
/// 四步：目标目录解析 → 同名检测 → 409 冲突（绝不静默覆盖）→ 写入并登记身份。
pub async fn fs_import(
    State(st): State<Arc<AppState>>,
    mut multipart: Multipart,
) -> Result<Response> {
    let p = st.project()?;
    p.assert_writable()?;
    let tmp_dir = p.objects.tmp_dir().to_path_buf();
    let mut dir_rel = String::new();
    let mut staged: Vec<StagedUpload> = Vec::new();

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|e| AppError::bad(format!("解析上传内容失败: {e}")))?
    {
        let field_name = field.name().unwrap_or("").to_string();
        if field_name == "dir" {
            dir_rel = field
                .text()
                .await
                .map_err(|e| AppError::bad(format!("读取 dir 字段失败: {e}")))?;
            continue;
        }
        if field_name != "file" {
            // 忽略未知字段，但必须把内容消费掉，否则后续字段无法解析
            let _ = field.bytes().await;
            continue;
        }
        let raw_name = field
            .file_name()
            .map(|s| s.to_string())
            .ok_or_else(|| AppError::bad("上传字段缺少文件名"))?;
        let name = sanitize_upload_name(&raw_name)?;

        let tmp = tmp_dir.join(format!("import-{}", uuid::Uuid::new_v4()));
        let mut guard = TmpCleanup(vec![tmp.clone()]);
        let mut f = tokio::fs::File::create(&tmp).await?;
        let mut written: u64 = 0;
        loop {
            let chunk = field
                .chunk()
                .await
                .map_err(|e| AppError::bad(format!("读取上传内容失败: {e}")))?;
            let Some(chunk) = chunk else { break };
            written += chunk.len() as u64;
            if written > UPLOAD_MAX_BYTES {
                return Err(AppError::too_large(format!(
                    "单个文件超过上限 {} 字节: {name}",
                    UPLOAD_MAX_BYTES
                )));
            }
            tokio::io::AsyncWriteExt::write_all(&mut f, &chunk).await?;
        }
        tokio::io::AsyncWriteExt::flush(&mut f).await?;
        drop(f);
        guard.disarm(); // 交给 staged 管理
        staged.push(StagedUpload {
            name,
            tmp,
        });
    }

    if staged.is_empty() {
        return Err(AppError::bad("未收到任何文件"));
    }

    let mut outer_guard = TmpCleanup(staged.iter().map(|s| s.tmp.clone()).collect());
    let outcome = blocking(move || {
        // 本次请求的所有暂存文件在离开作用域时清理（成功路径也无需单独删除）
        let _cleanup = TmpCleanup(staged.iter().map(|s| s.tmp.clone()).collect());

        // ---- 第 1 步：目标目录解析（相对路径 + 授权校验）----
        let dir = ProjectRoot::normalize_rel(&dir_rel)?;
        let dir_abs = p.root.resolve(&dir, true)?;
        if !dir_abs.is_dir() {
            return Err(AppError::bad("目标目录不存在"));
        }

        // ---- 第 2 步：同名检测（磁盘 + 元数据 + 本批内重复）----
        let mut conflicts: Vec<String> = Vec::new();
        let mut targets: Vec<(String, PathBuf, &StagedUpload)> = Vec::new();
        for s in &staged {
            let rel = if dir.is_empty() {
                s.name.clone()
            } else {
                format!("{dir}/{}", s.name)
            };
            let rel = ProjectRoot::normalize_rel(&rel)?;
            let abs = p.root.resolve(&rel, false)?;
            let same_in_batch = targets
                .iter()
                .any(|(r, _, _)| norm_path(r) == norm_path(&rel));
            if abs.exists()
                || p.db.find_asset_by_path(&rel)?.is_some()
                || same_in_batch
            {
                conflicts.push(s.name.clone());
            } else {
                targets.push((rel, abs, s));
            }
        }
        if !conflicts.is_empty() {
            return Ok(ImportOutcome::Conflict(conflicts));
        }

        // ---- 第 3 步：写入（create_new 保证不覆盖；中途失败整体回滚）----
        let now = crate::meta::db::Db::now_ms();
        let mut entries: Vec<Entry> = Vec::with_capacity(targets.len());
        let mut created: Vec<PathBuf> = Vec::new();
        let rollback = |created: &[PathBuf]| {
            for c in created {
                let _ = std::fs::remove_file(c);
            }
        };

        for (rel, abs, s) in &targets {
            use std::io::Write;
            if let Some(parent) = abs.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let mut dst = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(abs)
            {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    // 检查与写入之间的竞争：仍按冲突处理，不覆盖
                    rollback(&created);
                    return Ok(ImportOutcome::Conflict(vec![s.name.clone()]));
                }
                Err(e) => {
                    rollback(&created);
                    return Err(e.into());
                }
            };
            created.push(abs.clone());
            let copy = (|| -> std::io::Result<()> {
                let mut src = std::fs::File::open(&s.tmp)?;
                std::io::copy(&mut src, &mut dst)?;
                dst.flush()?;
                dst.sync_all()
            })();
            if let Err(e) = copy {
                // 半截文件必须删除，不留下不完整内容
                drop(dst);
                rollback(&created);
                return Err(AppError::internal(format!("写入文件失败: {e}")));
            }
            drop(dst);

            let md = std::fs::metadata(abs)?;
            let id = uuid::Uuid::new_v4().to_string();
            p.db.insert_asset(&AssetRow {
                id: id.clone(),
                rel_path: rel.clone(),
                status: "present".into(),
                file_id: crate::project::read_file_id(abs),
                volume_id: None,
                size: md.len() as i64,
                mtime_ms: mtime_ms(&md),
                content_hash: None,
                baseline_hash: None,
                baseline_version_id: None,
                versioned: false,
                created_at: now,
                updated_at: now,
            })?;
            let name = rel.rsplit('/').next().unwrap_or(rel).to_string();
            let mime = mime_of(&name);
            entries.push(Entry {
                name: name.clone(),
                rel_path: rel.clone(),
                is_dir: false,
                size: md.len() as i64,
                mtime_ms: mtime_ms(&md),
                kind: classify(&name, mime.as_deref()).to_string(),
                mime,
                asset_id: Some(id),
                versioned: false,
                status: Some("present".into()),
                version_count: 0,
                tags: Vec::new(),
            });
        }
        Ok(ImportOutcome::Done(entries))
    })
    .await;
    outer_guard.disarm();

    match outcome? {
        ImportOutcome::Done(entries) => Ok(Json(entries).into_response()),
        ImportOutcome::Conflict(names) => {
            let body = serde_json::json!({
                "code": "conflict",
                "message": format!("目标目录已有同名文件，未导入：{}", names.join("、")),
                "conflict": names,
            });
            Ok((StatusCode::CONFLICT, Json(body)).into_response())
        }
    }
}

// ================= 版本 =================

pub async fn version_create(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<CreateVersionReq>,
) -> Result<Json<VersionDto>> {
    let p = st.project()?;
    let v = blocking(move || {
        let a = p.db.get_asset(&id)?;
        let v = vsvc::create_version(
            &p,
            &a,
            req.display_name.as_deref(),
            req.note.as_deref(),
            None,
        )?;
        Ok(vsvc::to_dto(&v))
    })
    .await?;
    Ok(Json(v))
}

pub async fn version_from_file(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<VersionFromFileReq>,
) -> Result<Json<VersionDto>> {
    let p = st.project()?;
    let v = blocking(move || {
        let a = p.db.get_asset(&id)?;
        // 来源可以是项目内任意已授权文件：先拷贝到目标文件位置再发布快照
        let src_rel = ProjectRoot::normalize_rel(&req.source_path)?;
        let src_abs = p.root.resolve(&src_rel, true)?;
        if !src_abs.is_file() {
            return Err(AppError::bad("来源必须是普通文件"));
        }
        // 检查与工作文件是否相同（同路径不应作为「新版本」来源）
        if norm_path(&src_rel) == norm_path(&a.rel_path) {
            return Err(AppError::bad("来源与工作文件相同，请直接用「保存新版本」"));
        }
        // 目标工作文件将被覆盖：先备份到临时区，失败可恢复
        let target_abs = p.root.resolve(&a.rel_path, false)?;
        let backup = if target_abs.is_file() {
            let bak = p.objects.tmp_dir().join(format!("backup-{}", uuid::Uuid::new_v4()));
            std::fs::copy(&target_abs, &bak)?;
            Some(bak)
        } else {
            None
        };
        let v = vsvc::create_version(
            &p,
            &a,
            req.display_name.as_deref(),
            req.note.as_deref(),
            Some(&src_rel),
        );
        match v {
            Ok(v) => {
                // 安全更新工作文件为新内容
                if let Some(parent) = target_abs.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                crate::api::files::write_file_atomic(&target_abs, &std::fs::read(&src_abs)?)?;
                let (h, sz) = ObjectStore::hash_file(&target_abs)?;
                let md = std::fs::metadata(&target_abs)?;
                p.db.update_asset_observed(
                    &a.id,
                    sz as i64,
                    mtime_ms(&md),
                    Some(&h),
                    a.file_id.as_deref(),
                    a.volume_id.as_deref(),
                )?;
                if let Some(b) = backup {
                    let _ = std::fs::remove_file(b);
                }
                Ok(vsvc::to_dto(&v))
            }
            Err(e) => {
                // 恢复原工作文件（若有备份）
                if let Some(b) = backup {
                    let _ = std::fs::copy(&b, &target_abs);
                    let _ = std::fs::remove_file(b);
                }
                Err(e)
            }
        }
    })
    .await?;
    Ok(Json(v))
}

pub async fn enable_versioning(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        p.db.set_asset_versioned(&id, true)?;
        Ok(serde_json::json!({ "versioned": true }))
    })
    .await
    .map(Json)
}

pub async fn asset_rebind(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<OpenProjectReq>,
) -> Result<Json<AssetDetail>> {
    let p = st.project()?;
    let detail = blocking(move || {
        p.assert_writable()?;
        let new_rel = ProjectRoot::normalize_rel(&req.path)?;
        // 目标不能被其他身份占用
        if let Some(other) = p.db.find_asset_by_path(&new_rel)? {
            if other.id != id {
                return Err(AppError::conflict("该路径已属于另一个文件记录"));
            }
        }
        let abs = p.root.resolve(&new_rel, true)?;
        if !abs.is_file() {
            return Err(AppError::bad("只能绑定到普通文件"));
        }
        p.db.update_asset_path(&id, &new_rel)?;
        p.db.set_asset_status(&id, "present")?;
        p.db.clear_rebind_candidates(&id)?;
        let (h, sz) = ObjectStore::hash_file(&abs)?;
        let md = std::fs::metadata(&abs)?;
        p.db.update_asset_observed(&id, sz as i64, mtime_ms(&md), Some(&h), None, None)?;
        build_detail(&p, &id, None)
    })
    .await?;
    Ok(Json(detail))
}

pub async fn asset_dismiss_rebind(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.db.clear_rebind_candidates(&id)?;
        Ok(serde_json::json!({ "dismissed": true }))
    })
    .await
    .map(Json)
}

pub async fn asset_set_tags(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SetTagsReq>,
) -> Result<Json<Vec<TagCount>>> {
    let p = st.project()?;
    let tags = blocking(move || {
        p.assert_writable()?;
        p.db.set_asset_tags(&id, &req.tags)?;
        p.db.tags_for_asset(&id)
    })
    .await?;
    Ok(Json(tags))
}

pub async fn version_get(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<VersionDto>> {
    let p = st.project()?;
    Ok(Json(blocking(move || {
        let v = p.db.get_version(&id)?;
        Ok(vsvc::to_dto(&v))
    })
    .await?))
}

pub async fn version_patch(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PatchVersionReq>,
) -> Result<Json<VersionDto>> {
    let p = st.project()?;
    Ok(Json(blocking(move || {
        p.assert_writable()?;
        let name = req.display_name.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());
        p.db.patch_version(&id, name, req.note.as_deref())?;
        let v = p.db.get_version(&id)?;
        Ok(vsvc::to_dto(&v))
    })
    .await?))
}

pub async fn version_delete(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Response> {
    let p = st.project()?;
    let r = blocking(move || {
        p.assert_writable()?;
        let (rels, inls) = p.db.version_references(&id)?;
        if !rels.is_empty() || !inls.is_empty() {
            // 返回可读的冲突详情，UI 展示后再由用户处理
            let mut relations = Vec::new();
            for rid in &rels {
                if let Ok(dto) = p.db.get_relation_dto(rid) {
                    relations.push(dto);
                }
            }
            let detail = DeleteVersionConflict {
                relations,
                inline_refs: Vec::new(),
                message: format!(
                    "该版本仍被 {} 条关联和 {} 条正文引用引用，未删除。请先处理引用。",
                    rels.len(),
                    inls.len()
                ),
            };
            return Ok(Either::Conflict(serde_json::to_value(detail)?));
        }
        p.db.delete_version(&id)?;
        Ok(Either::Ok(serde_json::json!({ "deleted": true })))
    })
    .await?;
    match r {
        Either::Ok(v) => Ok(Json(v).into_response()),
        Either::Conflict(v) => Ok((StatusCode::CONFLICT, Json(v)).into_response()),
    }
}

enum Either {
    Ok(serde_json::Value),
    Conflict(serde_json::Value),
}

pub async fn version_content(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Response> {
    let p = st.project()?;
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    blocking(move || {
        let v = p.db.get_version(&id)?;
        let abs = p.objects.path_for(&v.object_hash)?;
        if !abs.is_file() {
            return Err(AppError::not_found("历史内容对象缺失"));
        }
        let mt = v
            .media_type
            .clone()
            .or_else(|| mime_of(&v.original_name))
            .unwrap_or_else(|| "application/octet-stream".into());
        let disp = q.get("disposition").map(|s| s.as_str()).unwrap_or("inline");
        let dl_name = if disp == "attachment" {
            q.get("name").cloned()
        } else {
            None
        };
        // 历史快照强制只读；Content-Disposition 由 download_name 决定
        files::serve_file(&abs, &mt, &v.object_hash, range.as_deref(), dl_name.as_deref())
    })
    .await
}

pub async fn version_download(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Response> {
    let p = st.project()?;
    blocking(move || {
        let v = p.db.get_version(&id)?;
        let abs = p.objects.path_for(&v.object_hash)?;
        if !abs.is_file() {
            return Err(AppError::not_found("历史内容对象缺失"));
        }
        let mt = v
            .media_type
            .clone()
            .or_else(|| mime_of(&v.original_name))
            .unwrap_or_else(|| "application/octet-stream".into());
        // 历史导出使用原始文件名 + 显示名，避免覆盖工作文件
        let name = format!(
            "{}-{}-{}",
            v.original_name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&v.original_name),
            v.display_name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_"),
            v.original_name
                .rsplit_once('.')
                .map(|(_, e)| e)
                .unwrap_or("")
        );
        let name = name.trim_end_matches('-').to_string();
        files::serve_file(&abs, &mt, &v.object_hash, None, Some(&name))
    })
    .await
}

pub async fn version_restore(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<RestoreReq>,
) -> Result<Json<RestoreResp>> {
    let p = st.project()?;
    let r = blocking(move || {
        let v = p.db.get_version(&id)?;
        let a = p.db.get_asset(&v.asset_id)?;
        vsvc::restore_version(&p, &a, &v, &req.on_dirty, req.expected_hash.as_deref())
    })
    .await?;
    Ok(Json(r))
}

// ================= 关联 =================

pub async fn relation_create(
    State(st): State<Arc<AppState>>,
    Json(req): Json<CreateRelationReq>,
) -> Result<Json<RelationDto>> {
    let p = st.project()?;
    let dto = blocking(move || {
        p.assert_writable()?;
        let id = p.db.insert_relation(
            (&req.source.asset_id, req.source.version_id.as_deref()),
            (&req.target.asset_id, req.target.version_id.as_deref()),
            req.label.as_deref().filter(|s| !s.trim().is_empty()),
            req.description.as_deref(),
            "manual",
        )?;
        p.db.get_relation_dto(&id)
    })
    .await?;
    Ok(Json(dto))
}

pub async fn relation_patch(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PatchRelationReq>,
) -> Result<Json<RelationDto>> {
    let p = st.project()?;
    let dto = blocking(move || {
        p.assert_writable()?;
        let label = req.label.as_ref().map(|s| Some(s.as_str()).filter(|x| !x.trim().is_empty()));
        p.db.patch_relation(
            &id,
            label,
            req.description.as_ref().map(|s| Some(s.as_str())),
            req.target
                .as_ref()
                .map(|t| (t.asset_id.as_str(), t.version_id.as_deref())),
        )?;
        p.db.get_relation_dto(&id)
    })
    .await?;
    Ok(Json(dto))
}

pub async fn relation_delete(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        p.db.delete_relation(&id)?;
        Ok(serde_json::json!({ "deleted": true }))
    })
    .await
    .map(Json)
}

pub async fn relation_for(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<RelationsView>> {
    let p = st.project()?;
    let asset_id = q
        .get("assetId")
        .cloned()
        .ok_or_else(|| AppError::bad("缺少 assetId"))?;
    let version_id = q.get("versionId").cloned().filter(|s| !s.is_empty());
    Ok(Json(blocking(move || {
        p.db.relations_for(&asset_id, version_id.as_deref())
    })
    .await?))
}

/// 整图数据：所有节点与所有边，供关系网络图一次拉取。
///
/// 只含有关系的文件——孤立文件不进图，否则几千个文件的目录会糊成一片，
/// 恰恰看不出"关联"这件事。
pub async fn graph(State(st): State<Arc<AppState>>) -> Result<Json<GraphView>> {
    let p = st.project()?;
    Ok(Json(blocking(move || {
        let edges = p.db.all_relation_edges()?;
        let mut degree: HashMap<String, usize> = HashMap::new();
        for e in &edges {
            *degree.entry(e.source_asset_id.clone()).or_default() += 1;
            *degree.entry(e.target_asset_id.clone()).or_default() += 1;
        }
        let tags = p.db.tags_map()?;
        let mut nodes = Vec::new();
        for asset_id in degree.keys() {
            let Ok(row) = p.db.get_asset(asset_id) else {
                continue;
            };
            let versions = p
                .db
                .list_versions(asset_id)
                .unwrap_or_default()
                .into_iter()
                .map(|v| GraphVersion {
                    id: v.id,
                    display_name: v.display_name,
                })
                .collect();
            nodes.push(GraphNode {
                id: row.id.clone(),
                name: row
                    .rel_path
                    .rsplit('/')
                    .next()
                    .unwrap_or(&row.rel_path)
                    .to_string(),
                kind: classify(
                    row.rel_path.rsplit('/').next().unwrap_or(&row.rel_path),
                    mime_of(&row.rel_path).as_deref(),
                )
                .to_string(),
                rel_path: row.rel_path.clone(),
                versioned: row.versioned,
                versions,
                tags: tags.get(&row.id).cloned().unwrap_or_default(),
                degree: *degree.get(&row.id).unwrap_or(&0),
            });
        }
        let edges = edges
            .into_iter()
            .map(|e| GraphEdgeDto {
                id: e.id,
                source_asset_id: e.source_asset_id,
                source_version_id: e.source_version_id,
                target_asset_id: e.target_asset_id,
                target_version_id: e.target_version_id,
                label: e.label,
                origin: e.origin,
            })
            .collect();
        Ok(GraphView { nodes, edges })
    })
    .await?))
}

// ================= 标签 =================

pub async fn tags_list(State(st): State<Arc<AppState>>) -> Result<Json<Vec<TagCount>>> {
    let p = st.project()?;
    Ok(Json(blocking(move || p.db.list_tags()).await?))
}

pub async fn tag_create(
    State(st): State<Arc<AppState>>,
    Json(req): Json<TagReq>,
) -> Result<Json<TagCount>> {
    let p = st.project()?;
    let t = blocking(move || {
        p.assert_writable()?;
        let id = p.db.ensure_tag(&req.name)?;
        let all = p.db.list_tags()?;
        all.into_iter()
            .find(|x| x.id == id)
            .ok_or_else(|| AppError::internal("标签创建失败"))
    })
    .await?;
    Ok(Json(t))
}

/// PATCH /api/tags/:id —— 改名或改颜色。
///
/// body 字段缺省 = 不改；`color: null` 或 `color: ""` = 清空颜色。
pub async fn tag_patch(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<PatchTagReq>,
) -> Result<Json<TagCount>> {
    let p = st.project()?;
    let t = blocking(move || {
        p.assert_writable()?;
        // Option<Option<String>> -> Option<Option<&str>>（颜色校验在 update_tag 内完成）
        let color = req.color.as_ref().map(|c| c.as_deref());
        p.db.update_tag(&id, req.name.as_deref(), color)?;
        p.db.list_tags()?
            .into_iter()
            .find(|x| x.id == id)
            .ok_or_else(|| AppError::not_found("标签不存在"))
    })
    .await?;
    Ok(Json(t))
}

pub async fn tag_delete(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.assert_writable()?;
        p.db.delete_tag(&id)?;
        Ok(serde_json::json!({ "deleted": true }))
    })
    .await
    .map(Json)
}

// ================= 批量操作 =================

/// 逐项执行的共用骨架：单项失败只记入 `failed`，不影响其它项。
///
/// 批量端点刻意不做全或无：本地单用户场景下“部分成功”比“整批回滚”更符合预期
/// （见 docs/API.md §7b）。调用方必须展示 `failed`。
fn run_batch<F>(ids: &[String], mut op: F) -> BatchResp
where
    F: FnMut(&str) -> Result<()>,
{
    let mut resp = BatchResp::default();
    for id in ids {
        match op(id) {
            Ok(()) => resp.ok.push(id.clone()),
            Err(e) => resp.failed.push(BatchFailure {
                asset_id: id.clone(),
                code: e.code().to_string(),
                message: e.message().to_string(),
            }),
        }
    }
    resp
}

/// POST /api/batch/enable-versioning
pub async fn batch_enable_versioning(
    State(st): State<Arc<AppState>>,
    Json(req): Json<BatchIdsReq>,
) -> Result<Json<BatchResp>> {
    let p = st.project()?;
    let resp = blocking(move || {
        p.assert_writable()?;
        Ok(run_batch(&req.asset_ids, |id| {
            // 先确认存在，让不存在的资产以 not_found 计入 failed 而不是静默成功
            let _ = p.db.get_asset(id)?;
            p.db.set_asset_versioned(id, true)
        }))
    })
    .await?;
    Ok(Json(resp))
}

/// POST /api/batch/tags —— 对每个资产：按名称加入 add，再按名称移除 remove。
pub async fn batch_tags(
    State(st): State<Arc<AppState>>,
    Json(req): Json<BatchTagsReq>,
) -> Result<Json<BatchResp>> {
    let p = st.project()?;
    let resp = blocking(move || {
        p.assert_writable()?;
        Ok(run_batch(&req.asset_ids, |id| {
            let _ = p.db.get_asset(id)?;
            let mut names: Vec<String> = p
                .db
                .tags_for_asset(id)?
                .into_iter()
                .map(|t| t.name)
                .collect();
            // 先加：ensure_tag 复用已有标签，不产生重复
            for name in &req.add {
                let name = name.trim();
                if name.is_empty() || names.iter().any(|n| n == name) {
                    continue;
                }
                p.db.ensure_tag(name)?;
                names.push(name.to_string());
            }
            // 再按名称移除
            let drop_set: Vec<&str> = req.remove.iter().map(|s| s.trim()).collect();
            names.retain(|n| !drop_set.contains(&n.as_str()));
            p.db.set_asset_tags(id, &names)
        }))
    })
    .await?;
    Ok(Json(resp))
}

// ================= 媒体与缩略图 =================

pub async fn media_asset(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Response> {
    let p = st.project()?;
    let range = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string());
    blocking(move || {
        let a = p.db.get_asset(&id)?;
        if a.status == "missing" {
            return Err(AppError::not_found("工作文件已缺失"));
        }
        let abs = p.root.resolve(&a.rel_path, true)?;
        // 授权后再确认目标是普通文件（防目录/设备）
        let md = std::fs::metadata(&abs)?;
        if !md.is_file() {
            return Err(AppError::bad("目标不是普通文件"));
        }
        let name = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path);
        let mt = mime_of(name).unwrap_or_else(|| "application/octet-stream".into());
        let etag = a
            .content_hash
            .clone()
            .unwrap_or_else(|| format!("{}-{}", a.mtime_ms, a.size));
        files::serve_file(&abs, &mt, &etag, range.as_deref(), None)
    })
    .await
}

pub async fn media_version(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Result<Response> {
    version_content(State(st), AxumPath(id), headers, Query(HashMap::new())).await
}

#[derive(Deserialize)]
pub struct SizeQuery {
    pub size: Option<String>,
}

pub async fn thumb_asset(
    State(st): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<SizeQuery>,
) -> Result<Response> {
    let p = st.project()?;
    let size = crate::thumb::ThumbSize::parse(q.size.as_deref());
    blocking(move || {
        let a = p.db.get_asset(&id)?;
        let name = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string();
        if classify(&name, mime_of(&name).as_deref()) != "image" {
            return Err(AppError::unsupported("该文件不支持缩略图"));
        }
        let abs = p.root.resolve(&a.rel_path, true)?;
        // 缓存键优先用内容哈希；缺失时用 mtime+size（缩略图仍可重建）
        let key = a
            .content_hash
            .clone()
            .unwrap_or_else(|| format!("{}-{}", a.mtime_ms, a.size));
        let cache = crate::thumb::ThumbCache::new(&p.linker_dir)?;
        let path = cache.get_or_create(&a.id, &key, &abs, size)?;
        let bytes = std::fs::read(&path)?;
        let mut h = axum::http::HeaderMap::new();
        h.insert(header::CONTENT_TYPE, "image/jpeg".parse().unwrap());
        h.insert(header::CACHE_CONTROL, "private, max-age=300".parse().unwrap());
        h.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().unwrap());
        Ok((StatusCode::OK, h, bytes).into_response())
    })
    .await
}

pub async fn thumb_warm(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ThumbWarmReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    let n = blocking(move || {
        let cache = crate::thumb::ThumbCache::new(&p.linker_dir)?;
        let mut ok = 0;
        for id in req.asset_ids.iter().take(200) {
            let Ok(a) = p.db.get_asset(id) else { continue };
            let name = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string();
            if classify(&name, mime_of(&name).as_deref()) != "image" {
                continue;
            }
            let Ok(abs) = p.root.resolve(&a.rel_path, true) else { continue };
            let key = a
                .content_hash
                .clone()
                .unwrap_or_else(|| format!("{}-{}", a.mtime_ms, a.size));
            if cache
                .get_or_create(&a.id, &key, &abs, crate::thumb::ThumbSize::S256)
                .is_ok()
            {
                ok += 1;
            }
        }
        Ok(ok)
    })
    .await?;
    Ok(Json(serde_json::json!({ "generated": n })))
}

// ================= 编辑 =================

pub async fn edit_open(
    State(st): State<Arc<AppState>>,
    AxumPath(asset_id): AxumPath<String>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<EditOpenResp>> {
    let p = st.project()?;
    let client_id = q
        .get("clientId")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let r = blocking(move || {
        let a = p.db.get_asset(&asset_id)?;
        let abs = p.root.resolve(&a.rel_path, true)?;
        let (content, hash) = files::read_with_hash(&abs, EDIT_MAX_BYTES)?;
        p.db.upsert_edit_session(&a.id, &client_id, &hash)?;
        let revision = p
            .db
            .list_versions(&a.id)
            .map(|v| v.len() as i64)
            .unwrap_or(0);
        let name = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_string();
        let mt = mime_of(&name).unwrap_or_else(|| "text/plain".into());
        Ok(EditOpenResp {
            content,
            opened_hash: hash.to_string(),
            revision,
            media_type: mt,
            asset_id: a.id,
            rel_path: a.rel_path,
            client_id,
        })
    })
    .await?;
    Ok(Json(r))
}

pub async fn edit_save(
    State(st): State<Arc<AppState>>,
    AxumPath(asset_id): AxumPath<String>,
    Json(req): Json<EditSaveReq>,
) -> Result<Response> {
    let p = st.project()?;
    let res = blocking(move || {
        p.assert_writable()?;
        let a = p.db.get_asset(&asset_id)?;
        let abs = p.root.resolve(&a.rel_path, false)?;

        // 冲突检测：磁盘当前内容是否仍是用户打开时的那份
        let current = if abs.is_file() {
            Some(files::read_with_hash(&abs, EDIT_MAX_BYTES).map(|(_, h)| h)?)
        } else {
            None
        };
        let changed = match &current {
            Some(c) => c != &req.opened_hash,
            None => true,
        };
        if changed && !req.force {
            let (cur_content, cur_hash) = match &abs.is_file() {
                true => {
                    let (c, h) = files::read_with_hash(&abs, EDIT_MAX_BYTES)?;
                    (c, h)
                }
                false => (String::new(), String::new()),
            };
            let body = EditConflictBody {
                code: "conflict",
                message: "文件已被其他程序或另一个标签页修改，未保存".into(),
                current: CurrentFile {
                    hash: cur_hash,
                    content: cur_content,
                    revision: p.db.list_versions(&a.id).map(|v| v.len() as i64)?,
                },
            };
            return Ok(Either::Conflict(serde_json::to_value(body)?));
        }

        // 原子写入
        let journal = p.db.journal_start(
            "edit-save",
            &serde_json::json!({ "assetId": a.id }),
        )?;
        let write = files::write_file_atomic(&abs, req.content.as_bytes());
        match write {
            Ok(()) => {
                let (hash, sz) = ObjectStore::hash_file(&abs)?;
                let md = std::fs::metadata(&abs)?;
                p.db.update_asset_observed(
                    &a.id,
                    sz as i64,
                    mtime_ms(&md),
                    Some(&hash),
                    a.file_id.as_deref(),
                    a.volume_id.as_deref(),
                )?;
                // 状态：与基线比较
                let status = match (&a.baseline_hash, &hash) {
                    (Some(b), h) if b == h => "present",
                    _ => "modified",
                };
                p.db.set_asset_status(&a.id, status)?;
                // 正文引用索引（工作文件级）
                let mut inline_n = 0usize;
                let is_md = a.rel_path.to_lowercase().ends_with(".md");
                if is_md {
                    if let Ok(n) =
                        vsvc::index_inline_refs(&p, &a.id, None, &req.content, &a.rel_path)
                    {
                        inline_n = n;
                    }
                }
                p.db.touch_edit_session(&a.id, &req.client_id, false)?;
                let _ = p.db.journal_finish(&journal, "committed");
                Ok(Either::Ok(serde_json::json!(EditSaveResp {
                    hash,
                    revision: p.db.list_versions(&a.id).map(|v| v.len() as i64)?,
                    inline_refs: inline_n,
                })))
            }
            Err(e) => {
                let _ = p.db.journal_finish(&journal, "failed");
                Err(e)
            }
        }
    })
    .await?;
    match res {
        Either::Ok(v) => Ok(Json(v).into_response()),
        Either::Conflict(v) => Ok((StatusCode::CONFLICT, Json(v)).into_response()),
    }
}

pub async fn edit_heartbeat(
    State(st): State<Arc<AppState>>,
    AxumPath(asset_id): AxumPath<String>,
    Json(req): Json<HeartbeatReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.db.touch_edit_session(&asset_id, &req.client_id, req.dirty)?;
        Ok(serde_json::json!({ "ok": true }))
    })
    .await
    .map(Json)
}

pub async fn edit_close(
    State(st): State<Arc<AppState>>,
    AxumPath(asset_id): AxumPath<String>,
    Json(req): Json<HeartbeatReq>,
) -> Result<Json<serde_json::Value>> {
    let p = st.project()?;
    blocking(move || {
        p.db.close_edit_session(&asset_id, &req.client_id)?;
        Ok(serde_json::json!({ "closed": true }))
    })
    .await
    .map(Json)
}

pub async fn edit_sessions(State(st): State<Arc<AppState>>) -> Result<Json<Vec<EditSessionDto>>> {
    let p = st.project()?;
    Ok(Json(blocking(move || p.db.list_edit_sessions()).await?))
}

// ================= 正文引用 =================

pub async fn inline_refs(
    State(st): State<Arc<AppState>>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Json<InlineView>> {
    let p = st.project()?;
    let asset_id = q
        .get("assetId")
        .cloned()
        .ok_or_else(|| AppError::bad("缺少 assetId"))?;
    let version_id = q.get("versionId").cloned().filter(|s| !s.is_empty());
    Ok(Json(
        blocking(move || p.db.inline_refs_for(&asset_id, version_id.as_deref())).await?,
    ))
}

pub async fn inline_resolve(
    State(st): State<Arc<AppState>>,
    Json(req): Json<ResolveInlineReq>,
) -> Result<Json<ResolveInlineResp>> {
    let p = st.project()?;
    let items = blocking(move || {
        let mut out: Vec<InlineItem> = Vec::new();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for link in inline::extract_links(&req.text) {
            let key = link.key();
            let is_image = link.is_image;
            let (aid, vid, resolvable) = match (&link.asset_id, &link.version_id) {
                (Some(a), v) => {
                    let ok = match v {
                        Some(vv) => p.db.get_version(vv).map(|x| x.asset_id == *a).unwrap_or(false),
                        None => p.db.get_asset(a).is_ok(),
                    };
                    (Some(a.clone()), v.clone(), ok)
                }
                _ => (None, None, false),
            };
            let name = link
                .name
                .clone()
                .unwrap_or_else(|| link.text.clone());
            if let Some(idx) = seen.get(&key).copied() {
                out[idx].occurrence += 1;
                continue;
            }
            seen.insert(key, out.len());
            out.push(InlineItem {
                asset_id: aid,
                version_id: vid,
                name,
                rel_path: link.target.clone(),
                is_image,
                occurrence: 1,
                resolvable,
            });
        }
        Ok(out)
    })
    .await?;
    Ok(Json(ResolveInlineResp { items }))
}

// ================= 事件（SSE） =================

pub async fn events(State(st): State<Arc<AppState>>) -> Result<Response> {
    // 定期心跳让前端知道连接存活；具体变化由前端在收到通知后按需重取。
    let mut iv = tokio::time::interval(std::time::Duration::from_secs(15));
    iv.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let (tx, rx) = tokio::sync::mpsc::channel::<std::io::Result<bytes::Bytes>>(4);
    let task = tokio::spawn(async move {
        loop {
            iv.tick().await;
            if tx
                .send(Ok(bytes::Bytes::from_static(b": keepalive\n\n")))
                .await
                .is_err()
            {
                break; // 客户端断开
            }
        }
    });
    let _ = st;
    let mut h = axum::http::HeaderMap::new();
    h.insert(header::CONTENT_TYPE, "text/event-stream".parse().unwrap());
    h.insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    // Body::from_stream 需要 Stream；用 tokio-util 的 ReaderStream 桥接 channel 不易，
    // 这里改用 unfold 风格的最小适配（见 ChannelStream）。
    let stream = ChannelStream {
        rx,
        _task: std::sync::Arc::new(AbortOnDrop(task)),
    };
    Ok((StatusCode::OK, h, Body::from_stream(stream)).into_response())
}

struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// 把 mpsc 接收端适配成 `Body::from_stream` 接受的 Stream。
struct ChannelStream {
    rx: tokio::sync::mpsc::Receiver<std::io::Result<bytes::Bytes>>,
    _task: std::sync::Arc<AbortOnDrop>,
}

impl futures_core::Stream for ChannelStream {
    type Item = std::io::Result<bytes::Bytes>;
    fn poll_next(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Self::Item>> {
        self.rx.poll_recv(cx)
    }
}

// ================= SPA 静态资源 =================

/// 前端资源（构建后由 rust-embed 嵌入）。
#[derive(rust_embed::Embed)]
#[folder = "../webui/dist"]
struct Assets;

pub async fn spa_fallback(uri: axum::http::Uri) -> Result<Response> {
    let path = uri.path().trim_start_matches('/');
    let path = if path.is_empty() { "index.html" } else { path };
    // 目录访问也要落到 index.html
    let candidate = if path.ends_with('/') {
        format!("{path}index.html")
    } else {
        path.to_string()
    };
    if let Some(f) = Assets::get(&candidate) {
        let mt = mime_guess::from_path(&candidate)
            .first_or_octet_stream()
            .essence_str()
            .to_string();
        let mut h = axum::http::HeaderMap::new();
        h.insert(
            header::CONTENT_TYPE,
            mt.parse().unwrap_or_else(|_| "application/octet-stream".parse().unwrap()),
        );
        if candidate.starts_with("assets/") {
            // 带哈希的构建产物可长期缓存
            h.insert(
                header::CACHE_CONTROL,
                "public, max-age=31536000, immutable".parse().unwrap(),
            );
        }
        return Ok((StatusCode::OK, h, f.data.into_owned()).into_response());
    }
    // SPA 路由：非静态资源一律返回 index.html
    if !path.contains('.') || path.is_empty() {
        if let Some(f) = Assets::get("index.html") {
            return Ok(Html(String::from_utf8_lossy(&f.data).to_string()).into_response());
        }
    }
    Err(AppError::not_found("资源不存在"))
}

/// 是否已嵌入前端（用于启动时友好提示）
pub fn embedded_frontend_ready() -> bool {
    Assets::get("index.html").is_some()
}
