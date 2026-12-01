//! 新文件登记：磁盘上出现了数据库还不知道的文件时，必须能立刻拿到身份。
//!
//! 回归背景：用户在资源管理器里建的文件，在文件监听事件到达之前就打开列表，
//! 曾因为条目没有 assetId 而既不能打开、也不能在右栏显示属性。

use linker::project::Project;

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

#[test]
fn unknown_file_gets_identity_on_demand() {
    let root = tmp_under_project("reg-file");
    std::fs::create_dir_all(root.join("设定")).unwrap();
    std::fs::write(root.join("设定/已有.png"), b"AAA").unwrap();

    let p = Project::open(&root).expect("打开项目失败");
    let scanned = p.scan_files().unwrap();
    p.reconcile(&scanned).unwrap();

    let known = p.db.find_asset_by_path("设定/已有.png").unwrap();
    assert!(known.is_some(), "既有文件应已登记");

    // 模拟「软件运行中在资源管理器新建文件」：磁盘有，库里没有。
    std::fs::write(root.join("设定/新建.png"), b"NEW").unwrap();
    assert!(
        p.db.find_asset_by_path("设定/新建.png").unwrap().is_none(),
        "新文件此刻尚未登记"
    );

    let row = p.register_file("设定/新建.png").expect("应能就地登记新文件");
    assert_eq!(row.rel_path, "设定/新建.png");
    assert!(!row.id.is_empty());
    assert_eq!(row.status, "present");
    assert!(!row.versioned, "新文件默认不纳入版本管理");

    // 再次登记必须幂等：同一条记录，不产生第二个身份。
    let again = p.register_file("设定/新建.png").expect("重复登记应成功");
    assert_eq!(again.id, row.id, "重复登记不得产生新身份");

    // 目录里本不存在的路径应报错而不是凭空造记录。
    assert!(p.register_file("设定/不存在.png").is_err());

    drop(p);
    std::fs::remove_dir_all(&root).ok();
}
