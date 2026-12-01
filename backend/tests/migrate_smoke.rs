//! 真实项目目录上的 schema 迁移冒烟测试。
//!
//! 用 Db::open 直接打开一个手工构造的 v1 库，确认：
//! 备份落盘、color 列补齐、版本号推进、既有标签与归属关系完整保留。

use linker::meta::db::Db;

fn tmp_under_project(prefix: &str) -> std::path::PathBuf {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crate 应有父目录")
        .join(".tmp");
    std::fs::create_dir_all(&base).expect("无法创建 .tmp");
    let dir = base.join(format!("{prefix}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("无法创建临时目录");
    dir
}

/// v1 结构的精简但完整的核心表：asset 必须有 rel_path_norm，
/// 否则 schema.sql 里的 CREATE UNIQUE INDEX 会在迁移时失败。
const V1_CORE: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS asset (
    id                  TEXT PRIMARY KEY,
    rel_path            TEXT NOT NULL,
    rel_path_norm       TEXT NOT NULL,
    kind                TEXT NOT NULL DEFAULT 'file' CHECK (kind IN ('file')),
    status              TEXT NOT NULL DEFAULT 'present'
                          CHECK (status IN ('present','modified','missing')),
    file_id             TEXT,
    volume_id           TEXT,
    size                INTEGER NOT NULL DEFAULT 0,
    mtime_ms            INTEGER NOT NULL DEFAULT 0,
    content_hash        TEXT,
    baseline_hash       TEXT,
    baseline_version_id TEXT,
    versioned           INTEGER NOT NULL DEFAULT 0,
    created_at          INTEGER NOT NULL,
    updated_at          INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS tag (id TEXT PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS asset_tag (
    asset_id TEXT NOT NULL REFERENCES asset(id) ON DELETE CASCADE,
    tag_id   TEXT NOT NULL REFERENCES tag(id) ON DELETE CASCADE,
    PRIMARY KEY (asset_id, tag_id)
);
";

#[test]
fn v1_project_upgrades_without_losing_tags() {
    let dir = tmp_under_project("mig-smoke");
    let path = dir.join("metadata.sqlite");

    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(V1_CORE).unwrap();
        conn.execute("INSERT INTO meta VALUES('schema_version','1')", []).unwrap();
        conn.execute("INSERT INTO tag VALUES('t1','角色')", []).unwrap();
        conn.execute("INSERT INTO tag VALUES('t2','参考')", []).unwrap();
        conn.execute(
            "INSERT INTO asset(id,rel_path,rel_path_norm,created_at,updated_at)
             VALUES('a1','视觉设定/Q版设定.png','视觉设定/q版设定.png',0,0)",
            [],
        )
        .unwrap();
        conn.execute("INSERT INTO asset_tag VALUES('a1','t1')", []).unwrap();
        // 确认构造的确实是 v1：没有 color 列
        let has_color: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('tag') WHERE name='color'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_color, 0, "构造的旧库不应有 color 列");
    }

    let bak = dir.join("metadata.sqlite.bak-1");
    assert!(!bak.exists(), "迁移前不应有备份");

    let db = Db::open(&path).expect("v1 库应能升级到 v2");

    assert!(bak.is_file(), "必须生成 metadata.sqlite.bak-1");
    assert_eq!(
        db.get_meta("schema_version").unwrap().as_deref(),
        Some("2"),
        "版本号应推进到 2"
    );

    let c = db.lock();
    let n: i64 = c.query_row("SELECT count(*) FROM tag", [], |r| r.get(0)).unwrap();
    assert_eq!(n, 2, "两个标签都必须保留");

    let (name, color): (String, Option<String>) = c
        .query_row("SELECT name, color FROM tag WHERE id='t1'", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(name, "角色");
    assert_eq!(color, None, "既有标签 color 应为 NULL");

    let links: i64 = c
        .query_row("SELECT count(*) FROM asset_tag WHERE asset_id='a1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(links, 1, "资产与标签的归属关系必须保留");
    drop(c);
    drop(db);

    std::fs::remove_dir_all(&dir).ok();
}
