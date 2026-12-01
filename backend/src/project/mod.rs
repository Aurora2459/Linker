//! 项目层：打开/关闭、扫描、身份协调（FS-03）。
//!
//! 身份策略（BEHAVIOR §1，D12）：UUID 才是身份；路径、系统文件 ID、大小/时间、哈希都只是线索。
//! 无法唯一确定时保留缺失记录并提供手动重绑候选，绝不按猜测转移元数据。

use crate::error::{AppError, Result};
use crate::meta::db::{Db, FORMAT_VERSION};
use crate::model::ProjectInfo;
use crate::paths::{ProjectRoot, MANAGED_DIR};
use crate::version::objects::{mtime_ms, ObjectStore};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectJson {
    pub app: String,
    pub format_version: i64,
    pub project_id: String,
    pub name: String,
    pub created_at: i64,
}

/// 一个已打开的项目。持有根路径、管理目录、数据库、对象存储。
pub struct Project {
    pub root: ProjectRoot,
    pub linker_dir: PathBuf,
    pub db: Db,
    pub objects: ObjectStore,
    pub info: ProjectJson,
    pub read_only: bool,
}

impl Project {
    /// 打开已有目录作为项目：不存在管理目录则创建（不移动任何用户文件）。
    pub fn open(path: &Path) -> Result<Self> {
        let root = ProjectRoot::open(path)?;
        let linker_dir = root.as_path().join(MANAGED_DIR);
        std::fs::create_dir_all(&linker_dir)?;
        std::fs::create_dir_all(linker_dir.join("cache").join("thumbs"))?;

        let pj_path = linker_dir.join("project.json");
        let (info, read_only) = if pj_path.is_file() {
            let raw = std::fs::read_to_string(&pj_path)?;
            let pj: ProjectJson = serde_json::from_str(&raw)
                .map_err(|_| AppError::conflict("project.json 损坏，无法读取项目"))?;
            if pj.format_version > FORMAT_VERSION {
                // 更高格式 ⇒ 只读，拒绝降级写入
                (pj, true)
            } else {
                (pj, false)
            }
        } else {
            let pj = ProjectJson {
                app: "linker".into(),
                format_version: FORMAT_VERSION,
                project_id: uuid::Uuid::new_v4().to_string(),
                name: root
                    .as_path()
                    .file_name()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| "项目".into()),
                created_at: Db::now_ms(),
            };
            write_json_atomic(&pj_path, &pj)?;
            (pj, false)
        };

        let db = Db::open(&linker_dir.join("metadata.sqlite"))?;
        let objects = ObjectStore::new(&linker_dir)?;

        Ok(Self {
            root,
            linker_dir,
            db,
            objects,
            info,
            read_only,
        })
    }

    pub fn info(&self) -> Result<ProjectInfo> {
        let (total, missing) = self.db.count_assets()?;
        Ok(ProjectInfo {
            id: self.info.project_id.clone(),
            name: self.info.name.clone(),
            root: self.root.as_path().to_string_lossy().to_string(),
            format_version: self.info.format_version,
            read_only: self.read_only,
            asset_count: total,
            missing_count: missing,
        })
    }

    /// 断言可写（只读项目拒绝一切写入）
    pub fn assert_writable(&self) -> Result<()> {
        if self.read_only {
            return Err(AppError::conflict(
                "该项目由更新版本的 Linker 创建，已以只读方式打开",
            ));
        }
        Ok(())
    }

    // ---------------- 扫描 ----------------

    /// 扫描项目内所有普通文件（排除管理目录；不跟随符号链接目录）。
    pub fn scan_files(&self) -> Result<Vec<ScannedFile>> {
        let mut out = Vec::new();
        let root = self.root.as_path();
        let walker = walkdir::WalkDir::new(root)
            .follow_links(false)
            .min_depth(1)
            .into_iter()
            .filter_entry(|e| {
                // 排除管理目录（任意层级都不进入）
                !e.file_name()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(MANAGED_DIR)
            });
        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue, // 单个目录权限等问题不阻断整体扫描
            };
            let ft = entry.file_type();
            if !ft.is_file() {
                continue;
            }
            let abs = entry.path();
            let rel = match self.root.to_rel(abs) {
                Ok(r) => r,
                Err(_) => continue,
            };
            if rel.is_empty() || ProjectRoot::is_managed(&rel) {
                continue;
            }
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            out.push(ScannedFile {
                rel_path: rel.clone(),
                size: md.len() as i64,
                mtime_ms: mtime_ms(&md),
                file_id: read_file_id(abs),
                volume_id: None,
            });
        }
        out.sort_by(|a, b| a.rel_path.to_lowercase().cmp(&b.rel_path.to_lowercase()));
        Ok(out)
    }

    /// 登记单个文件（若尚未登记），返回它的资产行。
    ///
    /// 用于「磁盘上有、数据库还不知道」的即时兜底：用户刚在资源管理器里建的
    /// 文件，在文件监听事件到达之前就点开列表时，需要立刻拿到 assetId。
    /// 只做最低限度的登记，不触发全项目扫描。
    pub fn register_file(&self, rel_path: &str) -> Result<crate::meta::repo::AssetRow> {
        if let Some(existing) = self.db.find_asset_by_path(rel_path)? {
            return Ok(existing);
        }
        self.assert_writable()?;
        let abs = self.root.resolve(rel_path, true)?;
        let md = std::fs::metadata(&abs)?;
        if !md.is_file() {
            return Err(crate::error::AppError::bad("目标不是普通文件"));
        }
        let now = crate::meta::db::Db::now_ms();
        let row = crate::meta::repo::AssetRow {
            id: uuid::Uuid::new_v4().to_string(),
            rel_path: rel_path.to_string(),
            status: "present".into(),
            file_id: read_file_id(&abs),
            volume_id: None,
            size: md.len() as i64,
            mtime_ms: mtime_ms(&md),
            content_hash: None,
            baseline_hash: None,
            baseline_version_id: None,
            versioned: false,
            created_at: now,
            updated_at: now,
        };
        self.db.insert_asset(&row)?;
        Ok(row)
    }

    /// 把扫描结果与数据库身份协调。
    ///
    /// 规则：
    ///   1) 路径命中 ⇒ 同一身份，更新观测（size/mtime/file_id）。内容变更只更新状态，不自动建版本。
    ///   2) 路径未命中但 file_id 命中 ⇒ 外部重命名/移动，迁移路径（保持身份与历史）。
    ///   3) 路径未命中、file_id 未命中 ⇒ 新文件，建立新身份。
    ///   4) 数据库有记录但扫描未见到 ⇒ 保留身份，标记 missing，并给出重绑候选（按 大小+名称 匹配）。
    ///
    /// 绝不因「内容相同」自动合并身份。
    pub fn reconcile(&self, scanned: &[ScannedFile]) -> Result<ReconcileReport> {
        self.assert_writable()?;
        let existing = self.db.list_assets()?;
        let mut by_path: std::collections::HashMap<String, crate::meta::repo::AssetRow> =
            Default::default();
        let mut by_file_id: std::collections::HashMap<String, crate::meta::repo::AssetRow> =
            Default::default();
        for a in &existing {
            by_path.insert(crate::meta::repo::norm_path(&a.rel_path), a.clone());
            if let Some(fid) = &a.file_id {
                by_file_id.insert(fid.clone(), a.clone());
            }
        }

        let mut report = ReconcileReport::default();
        let mut seen_ids: std::collections::HashSet<String> = Default::default();
        let now = Db::now_ms();

        for f in scanned {
            let norm = crate::meta::repo::norm_path(&f.rel_path);
            // 1) 路径命中
            if let Some(a) = by_path.get(&norm) {
                seen_ids.insert(a.id.clone());
                let changed = a.size != f.size
                    || a.mtime_ms != f.mtime_ms
                    || a.file_id.as_deref() != f.file_id.as_deref();
                if changed {
                    let hash = if a.content_hash.is_some() || a.versioned {
                        ObjectStore::hash_file(&self.root.resolve(&f.rel_path, true)?)
                            .ok()
                            .map(|(h, _)| h)
                    } else {
                        None
                    };
                    self.db.update_asset_observed(
                        &a.id,
                        f.size,
                        f.mtime_ms,
                        hash.as_deref().or(a.content_hash.as_deref()),
                        f.file_id.as_deref(),
                        f.volume_id.as_deref(),
                    )?;
                    // 状态：与基线不同 = modified；无基线但已版本化 = modified；否则 present
                    let status = match (&a.baseline_hash, &hash) {
                        (Some(b), Some(h)) if b == h => "present",
                        (Some(_), _) => "modified",
                        (None, _) => {
                            if a.versioned {
                                "modified"
                            } else {
                                "present"
                            }
                        }
                    };
                    self.db.set_asset_status(&a.id, status)?;
                    report.updated += 1;
                } else if a.status != "present" {
                    self.db.set_asset_status(&a.id, "present")?;
                    report.updated += 1;
                }
                continue;
            }

            // 2) 文件 ID 命中 ⇒ 外部移动/重命名
            if let Some(fid) = &f.file_id {
                if let Some(a) = by_file_id.get(fid) {
                    if !seen_ids.contains(&a.id) && !by_path.contains_key(&norm) {
                        // 确认目标路径未被其他身份占用
                        self.db.update_asset_path(&a.id, &f.rel_path)?;
                        self.db.update_asset_observed(
                            &a.id,
                            f.size,
                            f.mtime_ms,
                            a.content_hash.as_deref(),
                            Some(fid),
                            f.volume_id.as_deref(),
                        )?;
                        self.db.set_asset_status(&a.id, "present")?;
                        self.db.clear_rebind_candidates(&a.id)?;
                        seen_ids.insert(a.id.clone());
                        report.moved += 1;
                        continue;
                    }
                }
            }

            // 3) 新文件
            let row = crate::meta::repo::AssetRow {
                id: uuid::Uuid::new_v4().to_string(),
                rel_path: f.rel_path.clone(),
                status: "present".into(),
                file_id: f.file_id.clone(),
                volume_id: f.volume_id.clone(),
                size: f.size,
                mtime_ms: f.mtime_ms,
                content_hash: None,
                baseline_hash: None,
                baseline_version_id: None,
                versioned: false,
                created_at: now,
                updated_at: now,
            };
            self.db.insert_asset(&row)?;
            seen_ids.insert(row.id);
            report.added += 1;
        }

        // 4) 缺失记录保留
        for a in &existing {
            if seen_ids.contains(&a.id) {
                continue;
            }
            if a.status != "missing" {
                self.db.set_asset_status(&a.id, "missing")?;
                report.missing += 1;
            }
            // 重绑候选：同名文件出现在别处（大小相同更可信）
            let fname = a.rel_path.rsplit('/').next().unwrap_or(&a.rel_path).to_lowercase();
            for f in scanned {
                let f2 = f.rel_path.rsplit('/').next().unwrap_or(&f.rel_path).to_lowercase();
                if f2 == fname && !by_path.contains_key(&crate::meta::repo::norm_path(&f.rel_path)) {
                    let reason = if f.size == a.size {
                        "同名且大小相同，可能是移动或重命名"
                    } else {
                        "同名文件，可能是移动或重命名"
                    };
                    self.db.add_rebind_candidate(
                        &a.id,
                        &f.rel_path,
                        reason,
                        Some(&format!("size={} mtime={}", f.size, f.mtime_ms)),
                    )?;
                }
            }
        }

        // 5) 工作文件的正文引用索引随重扫同步
        //    BEHAVIOR §4 要求「工作 Markdown 的引用随保存或外部重扫同步」。
        //    用户在外部编辑器改了引用后，索引必须跟着更新，否则反链会一直显示旧数据。
        //    索引失败不影响扫描结果本身，只影响正文引用视图，因此记警告而不中断。
        self.reindex_working_inline_refs(scanned);

        Ok(report)
    }

    /// 重建所有 Markdown 工作文件（非历史版本）的正文引用索引。
    ///
    /// `index_inline_refs` 是幂等的全量替换，重复调用安全。
    fn reindex_working_inline_refs(&self, scanned: &[ScannedFile]) {
        for f in scanned {
            let is_md = f
                .rel_path
                .rsplit('.')
                .next()
                .map(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
                .unwrap_or(false);
            if !is_md {
                continue;
            }
            let Ok(Some(a)) = self.db.find_asset_by_path(&f.rel_path) else {
                continue;
            };
            // 走受授权的路径解析，而不是手动拼 root
            let Ok(abs) = self.root.resolve(&f.rel_path, true) else {
                continue;
            };
            match std::fs::read_to_string(&abs) {
                Ok(text) => {
                    if let Err(e) = crate::version::service::index_inline_refs(
                        self,
                        &a.id,
                        None,
                        &text,
                        &a.rel_path,
                    ) {
                        tracing::warn!(asset_id = %a.id, error = %e, "工作文件正文引用索引重建失败");
                    }
                }
                Err(_) => {
                    // 非 UTF-8 或读取失败：清空旧索引，避免残留已删除的引用
                    let _ = self.db.replace_inline_refs(&a.id, None, &[]);
                }
            }
        }
    }

    /// 当前项目的所有目录（单层，用于树）
    pub fn list_dir(&self, dir_rel: &str) -> Result<Vec<DirEntry>> {
        let abs = self.root.resolve(dir_rel, true)?;
        let mut out = Vec::new();
        let rd = std::fs::read_dir(&abs)?;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.eq_ignore_ascii_case(MANAGED_DIR) {
                continue;
            }
            let ft = match e.file_type() {
                Ok(t) => t,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                continue; // 不跟随符号链接（BEHAVIOR §1）
            }
            let rel = if dir_rel.is_empty() {
                name.clone()
            } else {
                format!("{dir_rel}/{name}")
            };
            let md = match e.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            out.push(DirEntry {
                name,
                rel_path: rel,
                is_dir: ft.is_dir(),
                size: if ft.is_file() { md.len() as i64 } else { 0 },
                mtime_ms: mtime_ms(&md),
            });
        }
        out.sort_by(|a, b| match (a.is_dir, b.is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        });
        Ok(out)
    }

    /// 完整性检查：孤儿对象、遗留 tmp、未完成的日志
    pub fn integrity(&self) -> Result<crate::model::IntegrityResp> {
        let all = self.objects.list_all()?;
        let referenced: std::collections::HashSet<String> = {
            let conn = self.db.lock();
            let mut st = conn.prepare("SELECT DISTINCT object_hash FROM version")?;
            let rows = st.query_map([], |r| r.get::<_, String>(0))?;
            rows.collect::<rusqlite::Result<std::collections::HashSet<_>>>()?
        };
        let orphan_objects: Vec<String> = all
            .into_iter()
            .filter(|h| !referenced.contains(h))
            .collect();
        let mut orphan_tmp = Vec::new();
        if let Ok(rd) = std::fs::read_dir(self.objects.tmp_dir()) {
            for e in rd.flatten() {
                if let Some(n) = e.file_name().to_str() {
                    orphan_tmp.push(n.to_string());
                }
            }
        }
        let pending_journal = self
            .db
            .journal_pending()?
            .into_iter()
            .map(|(id, kind, _)| format!("{kind}:{id}"))
            .collect::<Vec<_>>();
        Ok(crate::model::IntegrityResp {
            orphan_count: orphan_objects.len(),
            orphan_objects,
            orphan_tmp,
            pending_journal,
        })
    }
}

/// 把 Markdown 链接目标按「正文所在目录」解析为项目内相对路径。
///
/// BEHAVIOR §4：普通相对路径按原文所属目录解释，而非快照对象存储目录。
/// 返回 None 表示是外部 URL、锚点或无法归一化的目标。
pub fn join_relative(source_rel: &str, target: &str) -> Option<String> {
    let t = target.trim();
    if t.is_empty() {
        return None;
    }
    // 外部链接/锚点/协议相对：不是项目内引用
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("data:")
        || lower.starts_with("mailto:")
        || lower.starts_with("//")
        || t.starts_with('#')
    {
        return None;
    }
    // 去掉锚点与 query
    let no_frag = t.split('#').next().unwrap_or(t);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    let decoded = percent_decode(no_query);
    let source_dir: Vec<&str> = if source_rel.is_empty() {
        Vec::new()
    } else {
        let mut p: Vec<&str> = source_rel.split('/').collect();
        p.pop(); // 去掉文件名，保留目录
        p
    };
    let mut stack: Vec<String> = source_dir.iter().map(|s| s.to_string()).collect();
    for seg in decoded.split('/') {
        match seg {
            "" | "." => continue,
            ".." => {
                stack.pop()?; // 越出项目根 ⇒ 不可解析
            }
            s => stack.push(s.to_string()),
        }
    }
    if stack.is_empty() {
        return None;
    }
    Some(stack.join("/"))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| -> Option<u8> {
                match b {
                    b'0'..=b'9' => Some(b - b'0'),
                    b'a'..=b'f' => Some(b - b'a' + 10),
                    b'A'..=b'F' => Some(b - b'A' + 10),
                    _ => None,
                }
            };
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

#[derive(Debug, Clone)]
pub struct ScannedFile {
    pub rel_path: String,
    pub size: i64,
    pub mtime_ms: i64,
    pub file_id: Option<String>,
    pub volume_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DirEntry {
    pub name: String,
    pub rel_path: String,
    pub is_dir: bool,
    pub size: i64,
    pub mtime_ms: i64,
}

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileReport {
    pub added: usize,
    pub moved: usize,
    pub updated: usize,
    pub missing: usize,
}

/// 读取平台文件 ID（作为身份线索，不是身份）
pub fn read_file_id(path: &Path) -> Option<String> {
    match file_id::get_file_id(path) {
        Ok(id) => {
            let s = format!("{id:?}");
            // 提取稳定部分作为字符串
            Some(s)
        }
        Err(_) => None,
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    let dir = path.parent().ok_or_else(|| AppError::internal("无效路径"))?;
    let tmp = dir.join(format!(".{}.tmp", uuid::Uuid::new_v4()));
    let data = serde_json::to_vec_pretty(v)?;
    std::fs::write(&tmp, &data)?;
    if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(&tmp) {
        let _ = f.sync_all();
    }
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        AppError::internal(format!("写入 project.json 失败: {e}"))
    })?;
    Ok(())
}
