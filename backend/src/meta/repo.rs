//! 资产、版本、标签、关联的仓储层。所有 SQL 集中在此，API 层不直接写 SQL。

use crate::error::{AppError, Result};
use crate::meta::db::Db;
use crate::model::*;
use rusqlite::{params, OptionalExtension, Row};

/// 关系查询的原始行：id, src_asset, src_version, tgt_asset, tgt_version,
/// label, description, origin, created_at。抽成别名以免每处重复九个字段。
type RawRelationRow = (
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    i64,
);

#[derive(Debug, Clone)]
pub struct AssetRow {
    pub id: String,
    pub rel_path: String,
    pub status: String,
    pub file_id: Option<String>,
    pub volume_id: Option<String>,
    pub size: i64,
    pub mtime_ms: i64,
    pub content_hash: Option<String>,
    pub baseline_hash: Option<String>,
    pub baseline_version_id: Option<String>,
    pub versioned: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone)]
pub struct VersionRow {
    pub id: String,
    pub asset_id: String,
    pub seq: i64,
    pub display_name: String,
    pub note: Option<String>,
    pub created_at: i64,
    pub object_hash: String,
    pub original_name: String,
    pub size: i64,
    pub media_type: Option<String>,
}

const ASSET_COLS: &str = "id, rel_path, status, file_id, volume_id, size, mtime_ms, content_hash, \
                          baseline_hash, baseline_version_id, versioned, created_at, updated_at";
const VERSION_COLS: &str =
    "id, asset_id, seq, display_name, note, created_at, object_hash, original_name, size, media_type";

fn asset_from_row(r: &Row<'_>) -> rusqlite::Result<AssetRow> {
    Ok(AssetRow {
        id: r.get(0)?,
        rel_path: r.get(1)?,
        status: r.get(2)?,
        file_id: r.get(3)?,
        volume_id: r.get(4)?,
        size: r.get(5)?,
        mtime_ms: r.get(6)?,
        content_hash: r.get(7)?,
        baseline_hash: r.get(8)?,
        baseline_version_id: r.get(9)?,
        versioned: r.get::<_, i64>(10)? != 0,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

fn version_from_row(r: &Row<'_>) -> rusqlite::Result<VersionRow> {
    Ok(VersionRow {
        id: r.get(0)?,
        asset_id: r.get(1)?,
        seq: r.get(2)?,
        display_name: r.get(3)?,
        note: r.get(4)?,
        created_at: r.get(5)?,
        object_hash: r.get(6)?,
        original_name: r.get(7)?,
        size: r.get(8)?,
        media_type: r.get(9)?,
    })
}

pub fn norm_path(rel: &str) -> String {
    rel.to_lowercase()
}

impl Db {
    // ---------------- 资产 ----------------

    pub fn get_asset(&self, id: &str) -> Result<AssetRow> {
        let conn = self.lock();
        conn.query_row(
            &format!("SELECT {ASSET_COLS} FROM asset WHERE id=?1"),
            params![id],
            asset_from_row,
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("文件记录不存在"))
    }

    pub fn find_asset_by_path(&self, rel: &str) -> Result<Option<AssetRow>> {
        let conn = self.lock();
        Ok(conn
            .query_row(
                &format!("SELECT {ASSET_COLS} FROM asset WHERE rel_path_norm=?1"),
                params![norm_path(rel)],
                asset_from_row,
            )
            .optional()?)
    }

    pub fn list_assets(&self) -> Result<Vec<AssetRow>> {
        let conn = self.lock();
        let mut st = conn.prepare(&format!(
            "SELECT {ASSET_COLS} FROM asset ORDER BY rel_path_norm"
        ))?;
        let rows = st.query_map([], asset_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn list_assets_under(&self, dir_rel: &str) -> Result<Vec<AssetRow>> {
        let prefix = if dir_rel.is_empty() {
            String::new()
        } else {
            format!("{}/", norm_path(dir_rel))
        };
        let conn = self.lock();
        let mut st = conn.prepare(&format!(
            "SELECT {ASSET_COLS} FROM asset WHERE rel_path_norm LIKE ?1 ESCAPE '\\' ORDER BY rel_path_norm"
        ))?;
        // 只取直接子项：LIKE 前缀 + 剩余部分不含 '/'
        let pat = format!("{prefix}%");
        let rows = st.query_map(params![pat], asset_from_row)?;
        let mut out = Vec::new();
        for r in rows {
            let a = r?;
            let rest = if prefix.is_empty() {
                a.rel_path.clone()
            } else if a.rel_path.len() > prefix.len() {
                a.rel_path[prefix.len()..].to_string()
            } else {
                continue;
            };
            if !rest.contains('/') {
                out.push(a);
            }
        }
        Ok(out)
    }

    pub fn insert_asset(&self, a: &AssetRow) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO asset(id, rel_path, rel_path_norm, kind, status, file_id, volume_id, size,
                               mtime_ms, content_hash, baseline_hash, baseline_version_id, versioned,
                               created_at, updated_at)
             VALUES(?1,?2,?3,'file',?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
            params![
                a.id,
                a.rel_path,
                norm_path(&a.rel_path),
                a.status,
                a.file_id,
                a.volume_id,
                a.size,
                a.mtime_ms,
                a.content_hash,
                a.baseline_hash,
                a.baseline_version_id,
                a.versioned as i64,
                a.created_at,
                a.updated_at
            ],
        )?;
        Ok(())
    }

    pub fn update_asset_path(&self, id: &str, rel: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE asset SET rel_path=?1, rel_path_norm=?2, updated_at=?3 WHERE id=?4",
            params![rel, norm_path(rel), Db::now_ms(), id],
        )?;
        Ok(())
    }

    pub fn update_asset_observed(
        &self,
        id: &str,
        size: i64,
        mtime: i64,
        hash: Option<&str>,
        file_id: Option<&str>,
        volume_id: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE asset SET size=?1, mtime_ms=?2, content_hash=?3, file_id=?4, volume_id=?5,
                              updated_at=?6 WHERE id=?7",
            params![size, mtime, hash, file_id, volume_id, Db::now_ms(), id],
        )?;
        Ok(())
    }

    pub fn set_asset_status(&self, id: &str, status: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE asset SET status=?1, updated_at=?2 WHERE id=?3",
            params![status, Db::now_ms(), id],
        )?;
        Ok(())
    }

    pub fn set_asset_versioned(&self, id: &str, on: bool) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE asset SET versioned=?1, updated_at=?2 WHERE id=?3",
            params![on as i64, Db::now_ms(), id],
        )?;
        Ok(())
    }

    pub fn delete_asset(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM asset WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn count_assets(&self) -> Result<(i64, i64)> {
        let conn = self.lock();
        let total: i64 = conn.query_row("SELECT count(*) FROM asset", [], |r| r.get(0))?;
        let missing: i64 = conn.query_row(
            "SELECT count(*) FROM asset WHERE status='missing'",
            [],
            |r| r.get(0),
        )?;
        Ok((total, missing))
    }

    // ---------------- 版本 ----------------

    pub fn list_versions(&self, asset_id: &str) -> Result<Vec<VersionRow>> {
        let conn = self.lock();
        let mut st = conn.prepare(&format!(
            "SELECT {VERSION_COLS} FROM version WHERE asset_id=?1 ORDER BY seq ASC"
        ))?;
        let rows = st.query_map(params![asset_id], version_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_version(&self, id: &str) -> Result<VersionRow> {
        let conn = self.lock();
        conn.query_row(
            &format!("SELECT {VERSION_COLS} FROM version WHERE id=?1"),
            params![id],
            version_from_row,
        )
        .optional()?
        .ok_or_else(|| AppError::not_found("版本不存在"))
    }

    pub fn next_version_seq(&self, asset_id: &str) -> Result<i64> {
        let conn = self.lock();
        let m: Option<i64> = conn.query_row(
            "SELECT MAX(seq) FROM version WHERE asset_id=?1",
            params![asset_id],
            |r| r.get(0),
        )?;
        Ok(m.unwrap_or(0) + 1)
    }

    /// 在事务内插入版本，同时更新 object 引用计数与 asset 基线。
    pub fn insert_version(&self, v: &VersionRow) -> Result<()> {
        let now = Db::now_ms();
        self.tx(|t| {
            t.execute(
                "INSERT INTO object(hash,size,ref_count,created_at) VALUES(?1,?2,1,?3)
                 ON CONFLICT(hash) DO UPDATE SET ref_count = ref_count + 1",
                params![v.object_hash, v.size, now],
            )?;
            t.execute(
                "INSERT INTO version(id, asset_id, seq, display_name, note, created_at, object_hash,
                                     original_name, size, media_type)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
                params![
                    v.id,
                    v.asset_id,
                    v.seq,
                    v.display_name,
                    v.note,
                    v.created_at,
                    v.object_hash,
                    v.original_name,
                    v.size,
                    v.media_type
                ],
            )?;
            t.execute(
                "UPDATE asset SET baseline_version_id=?1, baseline_hash=?2, versioned=1,
                                  updated_at=?3 WHERE id=?4",
                params![v.id, v.object_hash, now, v.asset_id],
            )?;
            Ok(())
        })
    }

    pub fn patch_version(&self, id: &str, name: Option<&str>, note: Option<&str>) -> Result<()> {
        let conn = self.lock();
        if let Some(n) = name {
            conn.execute(
                "UPDATE version SET display_name=?1 WHERE id=?2",
                params![n, id],
            )?;
        }
        if let Some(n) = note {
            conn.execute("UPDATE version SET note=?1 WHERE id=?2", params![n, id])?;
        }
        Ok(())
    }

    /// 删除版本记录；对象不回收（MVP 不自动清理）。
    pub fn delete_version(&self, id: &str) -> Result<()> {
        let v = self.get_version(id)?;
        self.tx(|t| {
            t.execute("DELETE FROM version WHERE id=?1", params![id])?;
            t.execute(
                "UPDATE object SET ref_count = MAX(ref_count - 1, 0) WHERE hash=?1",
                params![v.object_hash],
            )?;
            // 若删除的是基线，回退到剩余最新版本
            let remaining: Option<String> = t
                .query_row(
                    "SELECT id FROM version WHERE asset_id=?1 ORDER BY seq DESC LIMIT 1",
                    params![v.asset_id],
                    |r| r.get(0),
                )
                .optional()?;
            match remaining {
                Some(rid) => {
                    let h: String = t.query_row(
                        "SELECT object_hash FROM version WHERE id=?1",
                        params![rid],
                        |r| r.get(0),
                    )?;
                    t.execute(
                        "UPDATE asset SET baseline_version_id=?1, baseline_hash=?2, updated_at=?3
                         WHERE id=?4 AND baseline_version_id=?5",
                        params![rid, h, Db::now_ms(), v.asset_id, id],
                    )?;
                }
                None => {
                    t.execute(
                        "UPDATE asset SET baseline_version_id=NULL, baseline_hash=NULL, versioned=0,
                                          updated_at=?1 WHERE id=?2",
                        params![Db::now_ms(), v.asset_id],
                    )?;
                }
            }
            Ok(())
        })
    }

    /// 版本被引用的地方（删除前检查）
    pub fn version_references(&self, version_id: &str) -> Result<(Vec<String>, Vec<String>)> {
        let conn = self.lock();
        let mut st = conn.prepare("SELECT id FROM relation WHERE source_version_id=?1 OR target_version_id=?1")?;
        let rels = st
            .query_map(params![version_id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut st2 = conn.prepare("SELECT id FROM inline_ref WHERE source_version_id=?1 OR target_version_id=?1")?;
        let inls = st2
            .query_map(params![version_id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((rels, inls))
    }

    // ---------------- 标签 ----------------

    pub fn list_tags(&self) -> Result<Vec<TagCount>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT t.id, t.name, t.color,
                    (SELECT count(*) FROM asset_tag at WHERE at.tag_id=t.id)
             FROM tag t ORDER BY t.name",
        )?;
        let rows = st.query_map([], |r| {
            Ok(TagCount {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                count: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn tags_for_asset(&self, asset_id: &str) -> Result<Vec<TagCount>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT t.id, t.name, t.color, 0 FROM tag t
             JOIN asset_tag at ON at.tag_id=t.id WHERE at.asset_id=?1 ORDER BY t.name",
        )?;
        let rows = st.query_map(params![asset_id], |r| {
            Ok(TagCount {
                id: r.get(0)?,
                name: r.get(1)?,
                color: r.get(2)?,
                count: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn tags_map(&self) -> Result<std::collections::HashMap<String, Vec<String>>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT at.asset_id, t.name FROM asset_tag at JOIN tag t ON t.id=at.tag_id ORDER BY t.name",
        )?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let mut m: std::collections::HashMap<String, Vec<String>> = Default::default();
        for r in rows {
            let (a, t) = r?;
            m.entry(a).or_default().push(t);
        }
        Ok(m)
    }

    pub fn ensure_tag(&self, name: &str) -> Result<String> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AppError::bad("标签名不能为空"));
        }
        if name.chars().count() > 64 {
            return Err(AppError::bad("标签名过长"));
        }
        let conn = self.lock();
        if let Some(id) = conn
            .query_row("SELECT id FROM tag WHERE name=?1", params![name], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            return Ok(id);
        }
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO tag(id,name) VALUES(?1,?2)",
            params![id, name],
        )?;
        Ok(id)
    }

    /// 覆盖式设置资产标签（名称列表）。
    pub fn set_asset_tags(&self, asset_id: &str, names: &[String]) -> Result<()> {
        let mut ids = Vec::new();
        for n in names {
            let n = n.trim();
            if n.is_empty() {
                continue;
            }
            ids.push(self.ensure_tag(n)?);
        }
        self.tx(|t| {
            t.execute("DELETE FROM asset_tag WHERE asset_id=?1", params![asset_id])?;
            for id in &ids {
                t.execute(
                    "INSERT OR IGNORE INTO asset_tag(asset_id,tag_id) VALUES(?1,?2)",
                    params![asset_id, id],
                )?;
            }
            Ok(())
        })
    }

    /// 校验并归一化标签颜色。
    ///
    /// 只接受 `#RRGGBB`（7 字符，# 加 6 位十六进制，大小写不敏感），统一存大写。
    /// 空串视作“清空颜色”（返回 None）。服务端强制校验，不依赖前端。
    pub fn normalize_tag_color(raw: &str) -> Result<Option<String>> {
        let s = raw.trim();
        if s.is_empty() {
            return Ok(None);
        }
        let bytes = s.as_bytes();
        let ok = bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(|c| c.is_ascii_hexdigit());
        if !ok {
            return Err(AppError::bad("标签颜色必须是 #RRGGBB 形式"));
        }
        Ok(Some(s.to_ascii_uppercase()))
    }

    /// 改名 / 改颜色。
    ///
    /// `name`: None = 不改，Some = 改为该值（须非空、≤64 字符、不与其它标签重名）。
    /// `color`: None = 不改，Some(None) = 清空为 NULL，Some(Some(v)) = 设为 v（须为 #RRGGBB）。
    pub fn update_tag(
        &self,
        id: &str,
        name: Option<&str>,
        color: Option<Option<&str>>,
    ) -> Result<()> {
        let conn = self.lock();
        let exists: Option<String> = conn
            .query_row("SELECT id FROM tag WHERE id=?1", params![id], |r| r.get(0))
            .optional()?;
        if exists.is_none() {
            return Err(AppError::not_found("标签不存在"));
        }

        // 先把两种校验都做完，再开始写：避免“名字已改、颜色非法”留下半改状态。
        let new_color: Option<Option<String>> = match color {
            None => None,
            Some(None) => Some(None),
            Some(Some(raw)) => Some(Self::normalize_tag_color(raw)?),
        };

        if let Some(n) = name {
            let n = n.trim();
            if n.is_empty() {
                return Err(AppError::bad("标签名不能为空"));
            }
            if n.chars().count() > 64 {
                return Err(AppError::bad("标签名过长"));
            }
            // 重名检查：`idx_tag_name` 是唯一索引，这里给出更友好的 409 而不是内部错误
            let clash: Option<String> = conn
                .query_row(
                    "SELECT id FROM tag WHERE name=?1 AND id<>?2",
                    params![n, id],
                    |r| r.get(0),
                )
                .optional()?;
            if clash.is_some() {
                return Err(AppError::conflict(format!("标签名“{n}”已存在")));
            }
            conn.execute("UPDATE tag SET name=?1 WHERE id=?2", params![n, id])?;
        }

        match new_color {
            None => {}
            Some(v) => {
                conn.execute("UPDATE tag SET color=?1 WHERE id=?2", params![v, id])?;
            }
        }
        Ok(())
    }

    pub fn delete_tag(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute("DELETE FROM tag WHERE id=?1", params![id])?;
        Ok(())
    }

    // ---------------- 关联 ----------------

    /// 校验端点：版本必须属于该资产。
    pub fn validate_endpoint(&self, asset_id: &str, version_id: Option<&str>) -> Result<()> {
        // 资产存在
        let _ = self.get_asset(asset_id)?;
        if let Some(v) = version_id {
            let ver = self.get_version(v)?;
            if ver.asset_id != asset_id {
                return Err(AppError::bad("版本不属于指定资产"));
            }
        }
        Ok(())
    }

    pub fn insert_relation(
        &self,
        src: (&str, Option<&str>),
        tgt: (&str, Option<&str>),
        label: Option<&str>,
        desc: Option<&str>,
        origin: &str,
    ) -> Result<String> {
        self.validate_endpoint(src.0, src.1)?;
        self.validate_endpoint(tgt.0, tgt.1)?;
        // 完全重复提示（不禁止合法关系，只阻止误操作产生的完全同一条）
        let conn = self.lock();
        let dup: Option<String> = conn
            .query_row(
                "SELECT id FROM relation WHERE source_asset_id=?1 AND target_asset_id=?2
                 AND ifnull(source_version_id,'')=ifnull(?3,'')
                 AND ifnull(target_version_id,'')=ifnull(?4,'')
                 AND origin=?5 AND ifnull(label,'')=ifnull(?6,'')",
                params![src.0, tgt.0, src.1, tgt.1, origin, label],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = dup {
            return Err(AppError::conflict(format!(
                "相同的关联已存在（id={id}）"
            )));
        }
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO relation(id, source_asset_id, source_version_id, target_asset_id,
                                  target_version_id, label, description, origin, created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![id, src.0, src.1, tgt.0, tgt.1, label, desc, origin, Db::now_ms()],
        )?;
        Ok(id)
    }

    pub fn patch_relation(
        &self,
        id: &str,
        label: Option<Option<&str>>,
        desc: Option<Option<&str>>,
        target: Option<(&str, Option<&str>)>,
    ) -> Result<()> {
        {
            let conn = self.lock();
            let origin: String = conn
                .query_row("SELECT origin FROM relation WHERE id=?1", params![id], |r| r.get(0))
                .optional()?
                .ok_or_else(|| AppError::not_found("关联不存在"))?;
            if origin != "manual" {
                return Err(AppError::conflict("正文引用派生的关联不可直接编辑，请修改正文"));
            }
        }
        if let Some(t) = target {
            self.validate_endpoint(t.0, t.1)?;
        }
        let conn = self.lock();
        if let Some(l) = label {
            conn.execute("UPDATE relation SET label=?1 WHERE id=?2", params![l, id])?;
        }
        if let Some(d) = desc {
            conn.execute("UPDATE relation SET description=?1 WHERE id=?2", params![d, id])?;
        }
        if let Some((aid, vid)) = target {
            conn.execute(
                "UPDATE relation SET target_asset_id=?1, target_version_id=?2 WHERE id=?3",
                params![aid, vid, id],
            )?;
        }
        Ok(())
    }

    pub fn delete_relation(&self, id: &str) -> Result<()> {
        let conn = self.lock();
        let origin: Option<String> = conn
            .query_row("SELECT origin FROM relation WHERE id=?1", params![id], |r| r.get(0))
            .optional()?;
        let origin = origin.ok_or_else(|| AppError::not_found("关联不存在"))?;
        if origin != "manual" {
            return Err(AppError::conflict("正文引用派生的关联不可直接删除，请修改正文"));
        }
        conn.execute("DELETE FROM relation WHERE id=?1", params![id])?;
        Ok(())
    }

    fn endpoint_of(&self, asset_id: &str, version_id: Option<&str>) -> Result<Endpoint> {
        let a = self.get_asset(asset_id)?;
        let version_name = match version_id {
            Some(v) => self.get_version(v).ok().map(|x| x.display_name),
            None => None,
        };
        Ok(Endpoint {
            asset_id: a.id,
            asset_name: a
                .rel_path
                .rsplit('/')
                .next()
                .unwrap_or(&a.rel_path)
                .to_string(),
            asset_path: a.rel_path,
            version_id: version_id.map(|s| s.to_string()),
            version_name,
        })
    }

    /// 项目内全部关系边，供关系网络图一次性取数（避免按节点 N+1 请求）。
    ///
    /// 不返回 DTO：图只需要端点 id、方向与来源，省去逐条解析资产/版本名的开销。
    pub fn all_relation_edges(&self) -> Result<Vec<GraphEdge>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id, source_asset_id, source_version_id, target_asset_id,
                    target_version_id, label, origin
             FROM relation ORDER BY created_at",
        )?;
        let rows = st.query_map([], |r| {
            Ok(GraphEdge {
                id: r.get(0)?,
                source_asset_id: r.get(1)?,
                source_version_id: r.get(2)?,
                target_asset_id: r.get(3)?,
                target_version_id: r.get(4)?,
                label: r.get(5)?,
                origin: r.get(6)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 某资产/版本的关系（出/入）。文件级查询会包含其所有版本的关系。
    pub fn relations_for(&self, asset_id: &str, version_id: Option<&str>) -> Result<RelationsView> {
        let conn = self.lock();
        let (sql_where, args): (&str, Vec<String>) = match version_id {
            Some(v) => (
                "source_asset_id=?1 AND ifnull(source_version_id,'')=ifnull(?2,'')",
                vec![asset_id.to_string(), v.to_string()],
            ),
            None => ("source_asset_id=?1", vec![asset_id.to_string()]),
        };
        let mut st = conn.prepare(&format!(
            "SELECT id, source_asset_id, source_version_id, target_asset_id, target_version_id,
                    label, description, origin, created_at FROM relation WHERE {sql_where}
             ORDER BY created_at DESC"
        ))?;
        let raw_out: Vec<RawRelationRow> =
            st.query_map(rusqlite::params_from_iter(args.iter()), |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                    r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let (sql_where2, args2): (&str, Vec<String>) = match version_id {
            Some(v) => (
                "target_asset_id=?1 AND ifnull(target_version_id,'')=ifnull(?2,'')",
                vec![asset_id.to_string(), v.to_string()],
            ),
            None => ("target_asset_id=?1", vec![asset_id.to_string()]),
        };
        let mut st2 = conn.prepare(&format!(
            "SELECT id, source_asset_id, source_version_id, target_asset_id, target_version_id,
                    label, description, origin, created_at FROM relation WHERE {sql_where2}
             ORDER BY created_at DESC"
        ))?;
        let raw_in: Vec<RawRelationRow> =
            st2.query_map(rusqlite::params_from_iter(args2.iter()), |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?,
                    r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(st);
        drop(st2);
        drop(conn);

        let build = |raw: Vec<RawRelationRow>| -> Result<Vec<RelationDto>> {
            let mut out = Vec::new();
            for (id, sa, sv, ta, tv, label, desc, origin, created) in raw {
                out.push(RelationDto {
                    id,
                    label,
                    description: desc,
                    origin,
                    source: self.endpoint_of(&sa, sv.as_deref())?,
                    target: self.endpoint_of(&ta, tv.as_deref())?,
                    created_at: created,
                });
            }
            Ok(out)
        };
        Ok(RelationsView {
            r#out: build(raw_out)?,
            r#in: build(raw_in)?,
        })
    }

    pub fn get_relation_dto(&self, id: &str) -> Result<RelationDto> {
        let (sa, sv, ta, tv, label, desc, origin, created) = {
            let conn = self.lock();
            conn.query_row(
                "SELECT source_asset_id, source_version_id, target_asset_id, target_version_id,
                        label, description, origin, created_at FROM relation WHERE id=?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, i64>(7)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| AppError::not_found("关联不存在"))?
        };
        Ok(RelationDto {
            id: id.to_string(),
            label,
            description: desc,
            origin,
            source: self.endpoint_of(&sa, sv.as_deref())?,
            target: self.endpoint_of(&ta, tv.as_deref())?,
            created_at: created,
        })
    }

    // ---------------- 正文引用索引 ----------------

    /// 用解析结果整体替换某正文来源的 inline_ref 行（幂等）。
    pub fn replace_inline_refs(
        &self,
        src_asset: &str,
        src_version: Option<&str>,
        items: &[(String, Option<String>, i64, String)],
    ) -> Result<usize> {
        let now = Db::now_ms();
        self.tx(|t| {
            match src_version {
                Some(v) => {
                    t.execute(
                        "DELETE FROM inline_ref WHERE source_asset_id=?1 AND ifnull(source_version_id,'')=?2",
                        params![src_asset, v],
                    )?;
                }
                None => {
                    t.execute(
                        "DELETE FROM inline_ref WHERE source_asset_id=?1 AND source_version_id IS NULL",
                        params![src_asset],
                    )?;
                }
            }
            let mut n = 0;
            for (tgt_asset, tgt_ver, occ, ctx) in items {
                t.execute(
                    "INSERT INTO inline_ref(id, source_asset_id, source_version_id, target_asset_id,
                                            target_version_id, occurrence, context, updated_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    params![
                        uuid::Uuid::new_v4().to_string(),
                        src_asset,
                        src_version,
                        tgt_asset,
                        tgt_ver,
                        occ,
                        ctx,
                        now
                    ],
                )?;
                n += 1;
            }
            Ok(n)
        })
    }

    pub fn inline_refs_for(&self, asset_id: &str, version_id: Option<&str>) -> Result<InlineView> {
        type Raw = (String, String, Option<String>, String, Option<String>, i64);

        let collect_rows = |sql: &str, args: &[&dyn rusqlite::ToSql]| -> Result<Vec<Raw>> {
            let conn = self.lock();
            let mut st = conn.prepare(sql)?;
            let rows = st.query_map(rusqlite::params_from_iter(args.iter()), |r| {
                Ok((
                    r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?,
                ))
            })?;
            let out = rows.collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(out)
        };

        const OUT_SQL: &str = "SELECT id, source_asset_id, source_version_id, target_asset_id, \
                               target_version_id, occurrence FROM inline_ref WHERE source_asset_id=?1";
        const OUT_SQL_V: &str = "SELECT id, source_asset_id, source_version_id, target_asset_id, \
                                 target_version_id, occurrence FROM inline_ref \
                                 WHERE source_asset_id=?1 AND ifnull(source_version_id,'')=?2";
        const IN_SQL: &str = "SELECT id, source_asset_id, source_version_id, target_asset_id, \
                              target_version_id, occurrence FROM inline_ref WHERE target_asset_id=?1";
        const IN_SQL_V: &str = "SELECT id, source_asset_id, source_version_id, target_asset_id, \
                                target_version_id, occurrence FROM inline_ref \
                                WHERE target_asset_id=?1 AND ifnull(target_version_id,'')=?2";

        let (outgoing, incoming) = match version_id {
            Some(v) => (
                collect_rows(OUT_SQL_V, &[&asset_id, &v])?,
                collect_rows(IN_SQL_V, &[&asset_id, &v])?,
            ),
            None => (
                collect_rows(OUT_SQL, &[&asset_id])?,
                collect_rows(IN_SQL, &[&asset_id])?,
            ),
        };

        let mk = |raw: Vec<Raw>| -> Result<Vec<InlineRefDto>> {
            let mut out = Vec::with_capacity(raw.len());
            for (id, sa, sv, ta, tv, occ) in raw {
                let resolvable = self.get_asset(&ta).is_ok()
                    && match &tv {
                        Some(v) => self.get_version(v).map(|x| x.asset_id == ta).unwrap_or(false),
                        None => true,
                    };
                out.push(InlineRefDto {
                    id,
                    origin: "inline".to_string(),
                    occurrence: occ,
                    source: self.endpoint_of(&sa, sv.as_deref())?,
                    target: self.endpoint_of(&ta, tv.as_deref())?,
                    resolvable,
                });
            }
            Ok(out)
        };
        Ok(InlineView {
            r#out: mk(outgoing)?,
            r#in: mk(incoming)?,
        })
    }

    // ---------------- 操作日志 ----------------

    pub fn journal_start(&self, kind: &str, payload: &serde_json::Value) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO op_journal(id,kind,payload,state,created_at) VALUES(?1,?2,?3,'pending',?4)",
            params![id, kind, payload.to_string(), Db::now_ms()],
        )?;
        Ok(id)
    }

    pub fn journal_finish(&self, id: &str, state: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE op_journal SET state=?1 WHERE id=?2",
            params![state, id],
        )?;
        Ok(())
    }

    pub fn journal_pending(&self) -> Result<Vec<(String, String, String)>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id, kind, payload FROM op_journal WHERE state='pending' ORDER BY created_at",
        )?;
        let rows = st.query_map([], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---------------- 编辑会话 ----------------

    pub fn upsert_edit_session(&self, asset_id: &str, client_id: &str, opened_hash: &str) -> Result<String> {
        let now = Db::now_ms();
        let conn = self.lock();
        let existing: Option<String> = conn
            .query_row(
                "SELECT id FROM edit_session WHERE asset_id=?1 AND client_id=?2",
                params![asset_id, client_id],
                |r| r.get(0),
            )
            .optional()?;
        match existing {
            Some(id) => {
                conn.execute(
                    "UPDATE edit_session SET last_seen=?1 WHERE id=?2",
                    params![now, id],
                )?;
                Ok(id)
            }
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                conn.execute(
                    "INSERT INTO edit_session(id,asset_id,client_id,opened_hash,dirty,opened_at,last_seen)
                     VALUES(?1,?2,?3,?4,0,?5,?5)",
                    params![id, asset_id, client_id, opened_hash, now],
                )?;
                Ok(id)
            }
        }
    }

    pub fn touch_edit_session(&self, asset_id: &str, client_id: &str, dirty: bool) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "UPDATE edit_session SET last_seen=?1, dirty=?2 WHERE asset_id=?3 AND client_id=?4",
            params![Db::now_ms(), dirty as i64, asset_id, client_id],
        )?;
        Ok(())
    }

    pub fn close_edit_session(&self, asset_id: &str, client_id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM edit_session WHERE asset_id=?1 AND client_id=?2",
            params![asset_id, client_id],
        )?;
        Ok(())
    }

    pub fn list_edit_sessions(&self) -> Result<Vec<EditSessionDto>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT s.asset_id, a.rel_path, s.dirty, s.opened_at, s.last_seen
             FROM edit_session s JOIN asset a ON a.id=s.asset_id ORDER BY s.last_seen DESC",
        )?;
        let rows = st.query_map([], |r| {
            let rel: String = r.get(1)?;
            let name = rel.rsplit('/').next().unwrap_or(&rel).to_string();
            Ok(EditSessionDto {
                asset_id: r.get(0)?,
                rel_path: rel,
                name,
                dirty: r.get::<_, i64>(2)? != 0,
                opened_at: r.get(3)?,
                last_seen: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn dirty_edit_count(&self) -> Result<i64> {
        let conn = self.lock();
        Ok(conn.query_row(
            "SELECT count(*) FROM edit_session WHERE dirty=1",
            [],
            |r| r.get(0),
        )?)
    }

    // ---------------- 重绑候选 ----------------

    pub fn add_rebind_candidate(
        &self,
        asset_id: &str,
        rel_path: &str,
        reason: &str,
        evidence: Option<&str>,
    ) -> Result<()> {
        let conn = self.lock();
        // 同资产同路径只保留一条
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM rebind_candidate WHERE asset_id=?1 AND rel_path=?2",
                params![asset_id, rel_path],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_some() {
            return Ok(());
        }
        conn.execute(
            "INSERT INTO rebind_candidate(id,asset_id,rel_path,reason,evidence,created_at)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                uuid::Uuid::new_v4().to_string(),
                asset_id,
                rel_path,
                reason,
                evidence,
                Db::now_ms()
            ],
        )?;
        Ok(())
    }

    pub fn rebind_candidates(&self, asset_id: &str) -> Result<Vec<RebindCandidate>> {
        let conn = self.lock();
        let mut st = conn.prepare(
            "SELECT id, rel_path, reason, evidence FROM rebind_candidate WHERE asset_id=?1",
        )?;
        let rows = st.query_map(params![asset_id], |r| {
            Ok(RebindCandidate {
                id: r.get(0)?,
                rel_path: r.get(1)?,
                reason: r.get(2)?,
                evidence: r.get(3)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn clear_rebind_candidates(&self, asset_id: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM rebind_candidate WHERE asset_id=?1",
            params![asset_id],
        )?;
        Ok(())
    }
}
