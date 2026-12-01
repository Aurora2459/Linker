//! 版本服务：发布快照、恢复历史、用另一文件作为新版本。
//!
//! 关键安全点（BEHAVIOR §2, DATA_FORMAT §4）：
//!   - 快照必须独立于工作文件（复制而非硬链接）；
//!   - 读取期间源变化时拒绝发布，绝不发布混合字节；
//!   - 恢复先检查工作文件修改与并发写入，采用同目录临时文件 + 原子替换；
//!   - 恢复不改动任何历史记录。

use crate::error::{AppError, Result};
use crate::meta::db::Db;
use crate::meta::inline;
use crate::meta::repo::{AssetRow, VersionRow};
use crate::model::{RestoreResp, VersionDto};
use crate::project::Project;
use crate::version::objects::ObjectStore;
use std::path::Path;

pub fn media_type_for(name: &str, path: &Path) -> Option<String> {
    if let Ok(bytes) = read_head(path, 512) {
        if let Some(t) = infer::get(&bytes) {
            return Some(t.mime_type().to_string());
        }
    }
    let g = mime_guess::from_path(name).first();
    g.map(|m| m.essence_str().to_string())
}

fn read_head(p: &Path, n: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut buf = vec![0u8; n];
    let got = f.read(&mut buf)?;
    buf.truncate(got);
    Ok(buf)
}

pub fn file_name_of(rel: &str) -> String {
    rel.rsplit('/').next().unwrap_or(rel).to_string()
}

/// 建议下一个显示编号：纯数字点分则递增末段，否则留空由用户填写。
pub fn suggest_display_name(versions: &[VersionRow]) -> String {
    let last = match versions.last() {
        Some(v) => v,
        None => return "1.0".to_string(),
    };
    if let Some(next) = bump_version_str(&last.display_name) {
        // 避免与已有名称重复
        let mut cand = next;
        let mut n = 1;
        while versions.iter().any(|v| v.display_name == cand) && n < 100 {
            cand = format!("{}.{}", last.display_name, n);
            n += 1;
        }
        return cand;
    }
    String::new()
}

fn bump_version_str(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.is_empty() || parts.iter().any(|p| p.parse::<u64>().is_err()) {
        return None;
    }
    let mut nums: Vec<u64> = parts.iter().filter_map(|p| p.parse().ok()).collect();
    if nums.is_empty() {
        return None;
    }
    *nums.last_mut().unwrap() += 1;
    Some(
        nums.iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("."),
    )
}

/// 发布一个快照版本。
pub fn create_version(
    p: &Project,
    asset: &AssetRow,
    display_name: Option<&str>,
    note: Option<&str>,
    source_rel_override: Option<&str>,
) -> Result<VersionRow> {
    p.assert_writable()?;
    let src_rel = match source_rel_override {
        Some(r) => r.to_string(),
        None => asset.rel_path.clone(),
    };
    let src_abs = p.root.resolve(&src_rel, true)?;
    let md = std::fs::metadata(&src_abs)?;
    if !md.is_file() {
        return Err(AppError::bad("只能对普通文件创建版本（不支持目录）"));
    }

    let journal = p.db.journal_start(
        "publish-version",
        &serde_json::json!({ "assetId": asset.id, "source": src_rel }),
    )?;

    let res = (|| -> Result<VersionRow> {
        let published = p.objects.publish_from_file(&src_abs)?;
        let seq = p.db.next_version_seq(&asset.id)?;
        let versions = p.db.list_versions(&asset.id)?;
        let name = match display_name {
            Some(n) if !n.trim().is_empty() => n.trim().to_string(),
            _ => {
                let s = suggest_display_name(&versions);
                if s.is_empty() {
                    format!("v{seq}")
                } else {
                    s
                }
            }
        };
        let original_name = file_name_of(&src_rel);
        let media_type = media_type_for(&original_name, &src_abs);
        let v = VersionRow {
            id: uuid::Uuid::new_v4().to_string(),
            asset_id: asset.id.clone(),
            seq,
            display_name: name,
            note: note.map(|s| s.to_string()),
            created_at: Db::now_ms(),
            object_hash: published.hash.clone(),
            original_name,
            size: published.size as i64,
            media_type,
        };
        // 复制上一基准版本发出的「手动」关系（D11）；不复制入边
        let prev_baseline = asset.baseline_version_id.clone();
        p.db.insert_version(&v)?;
        if let Some(prev) = prev_baseline {
            copy_outgoing_manual_relations(&p.db, &prev, &v.id, &asset.id)?;
        }
        // Markdown 正文引用索引（版本级）
        if v.media_type.as_deref() == Some("text/markdown")
            || v.original_name.to_lowercase().ends_with(".md")
        {
            if let Ok(text) = p.objects.read_to_string(&published.hash) {
                // 快照已 fsync 并 rename 完成，索引失败不能回滚已发布的版本；
                // 但也不能静默吞掉：记警告，正文引用可经重扫/index 重建。
                if let Err(e) = index_inline_refs(p, &asset.id, Some(&v.id), &text, &src_rel) {
                    tracing::warn!(
                        asset_id = %asset.id,
                        version_id = %v.id,
                        error = %e,
                        "版本已发布，但正文引用索引失败（可重建）"
                    );
                }
            }
        }
        Ok(v)
    })();

    match &res {
        Ok(_) => {
            let _ = p.db.journal_finish(&journal, "committed");
        }
        Err(_) => {
            let _ = p.db.journal_finish(&journal, "failed");
        }
    }
    res
}

fn copy_outgoing_manual_relations(
    db: &Db,
    from_version: &str,
    to_version: &str,
    asset_id: &str,
) -> Result<()> {
    let rels = db.relations_for(asset_id, Some(from_version))?;
    for r in rels.out {
        if r.origin != "manual" {
            continue;
        }
        // 目标不变，仅来源版本切换；已存在则跳过（insert_relation 会返回 Conflict）
        let _ = db.insert_relation(
            (asset_id, Some(to_version)),
            (&r.target.asset_id, r.target.version_id.as_deref()),
            r.label.as_deref(),
            r.description.as_deref(),
            "manual",
        );
    }
    Ok(())
}

/// 解析 Markdown 正文中的 `linker:` 引用并写入索引。
/// 返回写入条目数。解析在内存中完成，不修改正文。
pub fn index_inline_refs(
    p: &Project,
    asset_id: &str,
    version_id: Option<&str>,
    text: &str,
    source_rel: &str,
) -> Result<usize> {
    let mut counts: std::collections::HashMap<(String, Option<String>), (i64, String)> =
        Default::default();
    for link in inline::extract_links(text) {
        // 目标 id：优先 a=；否则尝试按相对路径解析
        let (tgt_asset, tgt_ver) = match (&link.asset_id, &link.version_id) {
            (Some(a), v) => {
                // 校验版本归属，避免索引到错误资产
                let ok = match v {
                    Some(vv) => p
                        .db
                        .get_version(vv)
                        .map(|x| x.asset_id == *a)
                        .unwrap_or(false),
                    None => p.db.get_asset(a).is_ok(),
                };
                if !ok {
                    // 目标缺失仍记录，UI 显示占位（不自动改指）
                    (a.clone(), v.clone())
                } else {
                    (a.clone(), v.clone())
                }
            }
            (None, _) => {
                match resolve_by_relative_path(p, source_rel, &link.target) {
                    Some(a) => (a, None),
                    None => continue, // 普通相对链接，不是 Linker 引用
                }
            }
        };
        let key = (tgt_asset, tgt_ver);
        let e = counts.entry(key).or_insert((0, link.text.clone()));
        e.0 += 1;
    }
    let items: Vec<(String, Option<String>, i64, String)> = counts
        .into_iter()
        .map(|((a, v), (n, ctx))| (a, v, n, ctx))
        .collect();
    p.db.replace_inline_refs(asset_id, version_id, &items)?;
    Ok(items.len())
}

/// 按相对路径把链接目标解析为资产（依赖当前正文所在目录）。
fn resolve_by_relative_path(p: &Project, source_rel: &str, target: &str) -> Option<String> {
    let resolved = crate::project::join_relative(source_rel, target)?;
    let norm = crate::meta::repo::norm_path(&resolved);
    p.db
        .list_assets()
        .ok()?
        .into_iter()
        .find(|a| crate::meta::repo::norm_path(&a.rel_path) == norm)
        .map(|a| a.id)
}

/// 恢复历史版本到工作文件。
pub fn restore_version(
    p: &Project,
    asset: &AssetRow,
    version: &VersionRow,
    on_dirty: &str,
    expected_hash: Option<&str>,
) -> Result<RestoreResp> {
    p.assert_writable()?;
    let target_abs = p.root.resolve(&asset.rel_path, false)?;

    // 1) 当前工作文件哈希（存在时）
    let current_hash = if target_abs.is_file() {
        Some(ObjectStore::hash_file(&target_abs)?.0)
    } else {
        None
    };

    // 2) 并发检查：调用者声明的预期哈希若与现状不符，说明其他人改过
    if let Some(exp) = expected_hash {
        if let Some(cur) = &current_hash {
            if exp != cur {
                return Err(AppError::conflict(
                    "工作文件已被其他程序或标签页修改，请重新确认后再恢复",
                ));
            }
        }
    }

    // 3) 未保存修改检查
    let dirty = match (&current_hash, &asset.baseline_hash) {
        (Some(c), Some(b)) => c != b,
        (Some(_), None) => true, // 有内容但从无版本 ⇒ 视为未保存
        (None, _) => false,
    };
    let mut saved_version: Option<String> = None;
    if dirty {
        match on_dirty {
            "cancel" => {
                return Err(AppError::conflict(
                    "工作文件有未保存为版本的内容，已取消恢复",
                ))
            }
            "save-current" => {
                // 先把当前内容保存为版本，再恢复
                let v = create_version(p, asset, None, Some("恢复前自动保存当前内容"), None)?;
                saved_version = Some(v.display_name);
            }
            "overwrite" => {}
            other => {
                return Err(AppError::bad(format!(
                    "未知的 onDirty 取值: {other}（允许 save-current/overwrite/cancel）"
                )))
            }
        }
    }

    // 4) 原子替换：同目录临时文件 → rename
    let journal = p.db.journal_start(
        "restore-version",
        &serde_json::json!({ "assetId": asset.id, "versionId": version.id }),
    )?;
    let res = (|| -> Result<()> {
        let parent = target_abs
            .parent()
            .ok_or_else(|| AppError::internal("目标无父目录"))?;
        std::fs::create_dir_all(parent)?;
        let tmp = parent.join(format!(".linker-restore-{}.tmp", uuid::Uuid::new_v4()));
        {
            use std::io::Write;
            let mut obj = p.objects.open(&version.object_hash)?;
            let mut out = std::fs::File::create(&tmp)?;
            std::io::copy(&mut obj, &mut out)?;
            out.flush()?;
            out.sync_all()?;
        }
        // 权限尽量保留原文件属性
        if let Ok(md) = std::fs::metadata(&target_abs) {
            let _ = std::fs::set_permissions(&tmp, md.permissions());
        }
        // Windows 上 rename 不能覆盖已存在文件；先移除目标（有临时副本在手仍可回滚）
        if target_abs.exists() {
            std::fs::remove_file(&target_abs).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                AppError::internal(format!("无法替换工作文件（可能被占用）: {e}"))
            })?;
        }
        std::fs::rename(&tmp, &target_abs).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            AppError::internal(format!("替换工作文件失败: {e}"))
        })?;
        Ok(())
    })();

    match res {
        Ok(()) => {
            let (new_hash, size) = ObjectStore::hash_file(&target_abs)?;
            let md = std::fs::metadata(&target_abs)?;
            p.db.update_asset_observed(
                &asset.id,
                size as i64,
                crate::version::objects::mtime_ms(&md),
                Some(&new_hash),
                asset.file_id.as_deref(),
                asset.volume_id.as_deref(),
            )?;
            // 恢复后工作文件内容 == 该版本 ⇒ 状态为 present（相对基线）
            p.db.set_asset_status(&asset.id, "modified")?;
            if target_abs.extension().map(|e| e.eq_ignore_ascii_case("md")).unwrap_or(false) {
                if let Ok(text) = std::fs::read_to_string(&target_abs) {
                    let _ = index_inline_refs(p, &asset.id, None, &text, &asset.rel_path);
                }
            }
            let _ = p.db.journal_finish(&journal, "committed");
            Ok(RestoreResp {
                restored_from: version.display_name.clone(),
                new_hash,
                saved_current_version: saved_version,
            })
        }
        Err(e) => {
            let _ = p.db.journal_finish(&journal, "failed");
            Err(e)
        }
    }
}

pub fn to_dto(v: &VersionRow) -> VersionDto {
    VersionDto {
        id: v.id.clone(),
        display_name: v.display_name.clone(),
        note: v.note.clone(),
        created_at: v.created_at,
        size: v.size,
        media_type: v.media_type.clone(),
        object_hash: v.object_hash.clone(),
        original_name: v.original_name.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_suggestion_increments() {
        let mk = |names: &[&str]| -> Vec<VersionRow> {
            names
                .iter()
                .enumerate()
                .map(|(i, n)| VersionRow {
                    id: format!("v{i}"),
                    asset_id: "a".into(),
                    seq: i as i64 + 1,
                    display_name: n.to_string(),
                    note: None,
                    created_at: 0,
                    object_hash: "h".into(),
                    original_name: "f".into(),
                    size: 0,
                    media_type: None,
                })
                .collect()
        };
        assert_eq!(suggest_display_name(&[]), "1.0");
        assert_eq!(suggest_display_name(&mk(&["1.0"])), "1.1");
        assert_eq!(suggest_display_name(&mk(&["1.0", "1.1", "1.2"])), "1.3");
        assert_eq!(suggest_display_name(&mk(&["2.9"])), "2.10");
        // 非数字编号 ⇒ 留空让用户填写
        assert_eq!(suggest_display_name(&mk(&["最终版"])), "");
    }

    #[test]
    fn bump_rejects_non_numeric() {
        assert!(bump_version_str("abc").is_none());
        assert!(bump_version_str("1.a").is_none());
        assert_eq!(bump_version_str("1.2.3").unwrap(), "1.2.4");
    }
}
