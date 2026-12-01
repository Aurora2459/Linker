//! SQLite 元数据层。
//!
//! 并发策略：单个 `Mutex<Connection>` 保护所有访问。Linker 是单用户本地应用，
//! 写并发极低，互斥比连接池更简单且避免 `SQLITE_BUSY` 抖动。所有 DB 调用都在
//! `tokio::task::block_in_place` 或专用阻塞线程上执行（见 api 层），不阻塞运行时。

use crate::error::{AppError, Result};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

pub const SCHEMA_VERSION: i64 = 2;
pub const FORMAT_VERSION: i64 = 1;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    /// 库文件路径；内存库为 None（迁移时没有文件可备份）。
    path: Option<std::path::PathBuf>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "busy_timeout", 5000i64)?;
        // 限制内存占用，避免恶意/异常查询耗尽内存
        conn.pragma_update(None, "cache_size", -8000i64)?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: Some(path.to_path_buf()),
        };
        db.migrate()?;
        Ok(db)
    }

    /// 内存库，测试用。
    pub fn open_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let db = Self {
            conn: Arc::new(Mutex::new(conn)),
            path: None,
        };
        db.migrate()?;
        Ok(db)
    }

    pub fn lock(&self) -> MutexGuard<'_, Connection> {
        // 中毒的互斥锁（其他线程 panic）不阻断：我们只做错误传播式访问，
        // 恢复内部连接比整应用崩溃更安全。
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.lock();

        // 1) 建表（全部 CREATE TABLE IF NOT EXISTS，对新库直接建出最新结构）。
        //    这里还不能安全地依赖版本号：meta 表本身可能刚被建出来。
        conn.execute_batch(include_str!("schema.sql"))?;

        let cur: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key='schema_version'", [], |r| {
                r.get(0)
            })
            .optional()?;

        let Some(raw) = cur else {
            // 全新库：结构已是最新，直接登记版本号，不存在迁移，也不需要备份。
            conn.execute(
                "INSERT INTO meta(key,value) VALUES('schema_version',?1)",
                params![SCHEMA_VERSION.to_string()],
            )?;
            return Ok(());
        };

        let from: i64 = raw.parse().unwrap_or(0);
        if from > SCHEMA_VERSION {
            return Err(AppError::conflict(format!(
                "项目数据格式版本 {from} 高于本程序支持的 {SCHEMA_VERSION}，请升级 Linker（不会降级写入）"
            )));
        }
        if from == SCHEMA_VERSION {
            return Ok(()); // 已是最新，既不改结构也不备份
        }

        // 2) 需要迁移：先备份，再改结构。备份失败必须中止——不允许在没有备份的情况下动结构。
        self.backup_before_migrate(&conn, from)?;

        // 3) 结构变更与写入新版本号在同一事务内，避免“列已加、版本号没写”导致下次启动重复 ALTER。
        let tx = conn.transaction()?;
        match run_steps(&tx, from) {
            Ok(()) => {
                tx.execute(
                    "UPDATE meta SET value=?1 WHERE key='schema_version'",
                    params![SCHEMA_VERSION.to_string()],
                )?;
                tx.commit()?;
                Ok(())
            }
            Err(e) => {
                let _ = tx.rollback();
                Err(e)
            }
        }
    }

    /// 迁移前把库文件复制为 `<同目录>/metadata.sqlite.bak-<旧版本号>`。
    ///
    /// 只对文件库生效；内存库没有文件可备份（也就不可能损坏用户数据）。
    fn backup_before_migrate(&self, conn: &Connection, old_version: i64) -> Result<()> {
        let Some(src) = self.path.clone() else {
            return Ok(()); // 内存库
        };
        // WAL：不先 checkpoint 的话，最近的写入还留在 -wal 里，复制出的 .sqlite 会缺数据。
        conn.pragma_update(None, "wal_checkpoint", "TRUNCATE")?;

        let name = src
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "metadata.sqlite".to_string());
        let bak = src.with_file_name(format!("{name}.bak-{old_version}"));
        std::fs::copy(&src, &bak).map_err(|e| {
            AppError::internal(format!(
                "迁移前备份失败，已中止（未修改数据库结构）：{}",
                e
            ))
        })?;
        tracing::info!(from = old_version, to = SCHEMA_VERSION, backup = %bak.display(), "schema 迁移前已备份");
        Ok(())
    }

    // ---------- 通用小工具 ----------

    pub fn now_ms() -> i64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock();
        Ok(conn
            .query_row("SELECT value FROM meta WHERE key=?1", params![key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.lock();
        conn.execute(
            "INSERT INTO meta(key,value) VALUES(?1,?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    // ---------- 事务辅助 ----------

    /// 在单个事务中执行；闭包返回 Err 则回滚。
    pub fn tx<T>(&self, f: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<T>) -> Result<T> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        match f(&tx) {
            Ok(v) => {
                tx.commit()?;
                Ok(v)
            }
            Err(e) => {
                let _ = tx.rollback();
                Err(e)
            }
        }
    }
}

/// 按版本顺序执行迁移步骤（从 `from` 到 `SCHEMA_VERSION`）。
///
/// 调用方保证：已在事务内、已备份。这里只做结构变更，版本号由调用方在同一事务里写入。
/// 加新版本时在末尾追加 `if cur.get() < N { ... }` 即可，不要改写已发布的步骤。
fn run_steps(tx: &rusqlite::Transaction<'_>, from: i64) -> Result<()> {
    let cur = std::cell::Cell::new(from);

    // v1 -> v2：tag 增加 color TEXT（可空）；已有标签保持 NULL（使用主题默认色）。
    if cur.get() < 2 {
        add_column_if_missing(tx, "tag", "color", "TEXT")?;
        cur.set(2);
    }

    Ok(())
}

/// 幂等加列：`PRAGMA table_info(<table>)` 里已有该列就跳过 ALTER。
///
/// 表和列名只能来自本文件内的字面量（SQLite 不支持绑定 DDL 标识符），不支持外部输入。
fn add_column_if_missing(
    tx: &rusqlite::Transaction<'_>,
    table: &str,
    column: &str,
    decl: &str,
) -> Result<()> {
    let mut st = tx.prepare(&format!("PRAGMA table_info({table})"))?;
    let existing = st
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    drop(st);
    if existing.iter().any(|c| c.eq_ignore_ascii_case(column)) {
        return Ok(()); // 列已存在（例如上次迁移中断后重试），跳过
    }
    tx.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {decl}"))?;
    Ok(())
}

/// 行 → 结构体辅助
pub fn col_opt_string(r: &Row<'_>, idx: usize) -> rusqlite::Result<Option<String>> {
    r.get(idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在项目内的 `.tmp/` 下建临时目录。
    ///
    /// 显式避开 `std::env::temp_dir()`（Windows 上是 %TEMP%，即 C 盘）：
    /// 本项目硬约束是禁止向 C 盘写任何文件。
    fn tmp_under_project(prefix: &str) -> std::path::PathBuf {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("crate 应有父目录")
            .join(".tmp");
        std::fs::create_dir_all(&base).expect("无法创建 .tmp");
        let dir = base.join(format!(
            "{prefix}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("无法创建临时目录");
        dir
    }

    /// v1 的 tag 表定义（不含 color），用于构造“旧库”。
    const V1_SCHEMA: &str = "
        CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
        CREATE TABLE asset (
            id TEXT PRIMARY KEY, rel_path TEXT NOT NULL, rel_path_norm TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'file', status TEXT NOT NULL DEFAULT 'present',
            file_id TEXT, volume_id TEXT, size INTEGER NOT NULL DEFAULT 0,
            mtime_ms INTEGER NOT NULL DEFAULT 0, content_hash TEXT, baseline_hash TEXT,
            baseline_version_id TEXT, versioned INTEGER NOT NULL DEFAULT 0,
            created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
        );
        CREATE TABLE tag (id TEXT PRIMARY KEY, name TEXT NOT NULL);
        CREATE UNIQUE INDEX idx_tag_name ON tag(name);
        CREATE TABLE asset_tag (
            asset_id TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
            tag_id TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
            PRIMARY KEY (asset_id, tag_id)
        );
    ";

    /// 断言某表是否含某列（走 PRAGMA，不依赖 schema 文本）。
    fn has_column(conn: &Connection, table: &str, column: &str) -> bool {
        let mut st = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .unwrap();
        st.query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<rusqlite::Result<Vec<String>>>()
            .unwrap()
            .iter()
            .any(|c| c.eq_ignore_ascii_case(column))
    }

    #[test]
    fn schema_applies_and_is_idempotent() {
        let db = Db::open_memory().unwrap();
        assert_eq!(
            db.get_meta("schema_version").unwrap().as_deref(),
            Some(SCHEMA_VERSION.to_string().as_str())
        );
        // 再打开同一连接上的迁移不应破坏数据
        db.migrate().unwrap();
        let c = db.lock();
        let n: i64 = c
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(n >= 10, "expected core tables, got {n}");
    }

    #[test]
    fn foreign_keys_enforced() {
        let db = Db::open_memory().unwrap();
        let c = db.lock();
        let bad = c.execute(
            "INSERT INTO relation(id,source_asset_id,target_asset_id,origin,created_at)
             VALUES('r1','nope','nope2','manual',0)",
            [],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn tx_rolls_back_on_error() {
        let db = Db::open_memory().unwrap();
        let r: Result<()> = db.tx(|t| {
            t.execute(
                "INSERT INTO tag(id,name) VALUES('t1','x')",
                [],
            )?;
            Err(AppError::bad("boom"))
        });
        assert!(r.is_err());
        let c = db.lock();
        let n: i64 = c
            .query_row("SELECT count(*) FROM tag", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0);
    }

    #[test]
    fn higher_schema_version_is_rejected() {
        // 注意：临时文件写在项目内 .tmp/，不用 std::env::temp_dir()（那是 C 盘 %TEMP%）。
        let dir = tmp_under_project("lk-hi");
        let path = dir.join("metadata.sqlite");
        {
            let db = Db::open(&path).unwrap();
            db.set_meta("schema_version", "999").unwrap();
        }
        let reopened = Db::open(&path);
        assert!(reopened.is_err(), "高于程序的 schema_version 必须被拒绝");
        drop(reopened);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 验收 a：v1 库升级到 v2——备份文件被创建、列被加上、版本号被写入、原有标签没丢。
    #[test]
    fn v1_to_v2_migration_backs_up_and_adds_color() {
        let dir = tmp_under_project("lk-v1v2");
        let path = dir.join("metadata.sqlite");

        // 1) 手工建一个只含 v1 结构（tag 无 color）且 schema_version=1 的库，并放一条标签。
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(V1_SCHEMA).unwrap();
            conn.execute(
                "INSERT INTO meta(key,value) VALUES('schema_version','1')",
                [],
            )
            .unwrap();
            conn.execute("INSERT INTO tag(id,name) VALUES('t-old','旧标签')", [])
                .unwrap();
            assert!(!has_column(&conn, "tag", "color"), "构造的 v1 库不应有 color 列");
        }

        let bak = dir.join("metadata.sqlite.bak-1");
        assert!(!bak.exists(), "迁移前不应存在备份文件");

        // 2) 打开 → 触发 v1→v2 迁移。
        let db = Db::open(&path).unwrap();

        // 3) 备份文件已被创建，且是迁移前的旧库（不含 color 列）。
        assert!(bak.is_file(), "迁移前必须创建 metadata.sqlite.bak-1");
        {
            let old = Connection::open(&bak).unwrap();
            assert!(
                !has_column(&old, "tag", "color"),
                "备份必须是迁移前的结构"
            );
            let kept: String = old
                .query_row("SELECT name FROM tag WHERE id='t-old'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(kept, "旧标签", "备份应保留原有数据");
        }

        // 4) 迁移后：color 列存在、版本号为 2、旧标签还在（数据没丢）。
        {
            let c = db.lock();
            assert!(has_column(&c, "tag", "color"), "迁移后 tag 应有 color 列");
        }
        assert_eq!(
            db.get_meta("schema_version").unwrap().as_deref(),
            Some("2"),
            "迁移后 schema_version 必须是 2"
        );
        {
            let c = db.lock();
            let name: String = c
                .query_row("SELECT name FROM tag WHERE id='t-old'", [], |r| r.get(0))
                .expect("迁移不得删除已有标签");
            assert_eq!(name, "旧标签");
            // 已有标签的颜色应为 NULL（用主题默认色）
            let color: Option<String> = c
                .query_row("SELECT color FROM tag WHERE id='t-old'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(color, None, "旧标签迁移后 color 应为 NULL");
        }
        drop(db);

        // 5) 幂等：再次打开同一个 v2 库——不报错、不重复 ALTER、不产生新备份。
        let db2 = Db::open(&path).expect("对已是 v2 的库再次 open 不应报错");
        {
            let c = db2.lock();
            assert!(has_column(&c, "tag", "color"));
        }
        assert_eq!(db2.get_meta("schema_version").unwrap().as_deref(), Some("2"));
        assert!(
            !dir.join("metadata.sqlite.bak-2").exists(),
            "已是当前版本的库不应产生新备份"
        );
        drop(db2);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 验收 b 的独立版本：迁移步骤本身幂等（列已存在时跳过 ALTER，不报错）。
    #[test]
    fn migration_steps_are_idempotent() {
        let db = Db::open_memory().unwrap();
        // 已是 v2 结构，再跑一遍 v1→v2 步骤不应报 "duplicate column name"。
        for _ in 0..2 {
            db.tx(|t| run_steps(t, 1)).expect("重复执行迁移步骤必须幂等");
        }
        let c = db.lock();
        assert!(has_column(&c, "tag", "color"));
    }
}
