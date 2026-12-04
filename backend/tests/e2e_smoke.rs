//! 端到端冒烟测试：进程内启动真实服务，走完整业务链路。
//!
//! 覆盖 ACCEPTANCE.md 的 U01–U08 关键路径（不含需要 GUI/外部软件的部分）。
//! 使用临时合成项目，绝不触碰任何真实资产。

use std::sync::Arc;

use linker::api::{security::Auth, AppState};
use linker::provider::NullProvider;
use serde_json::{json, Value};

struct Harness {
    base: String,
    token: String,
    client: reqwest::Client,
    _handle: linker::ServerHandle,
}

impl Harness {
    async fn start() -> Self {
        let auth = Auth::new(0);
        let state = Arc::new(AppState {
            auth,
            version: linker::VERSION.to_string(),
            port: 0,
            project: std::sync::RwLock::new(None),
            ui: Arc::new(NullProvider),
            shutdown: tokio::sync::Notify::new(),
        });
        let handle = linker::start_server(state, 0).await.expect("服务启动失败");
        let base = format!("http://127.0.0.1:{}", handle.port);
        // start_server 在得知实际端口后会重建 Auth 并生成新 token，
        // 因此权威 token 只能从 ServerHandle 读取，而不是入参 state。
        let token = handle.token.clone();
        Harness {
            base,
            token,
            // 302 会被自动跟随，那样 Set-Cookie 就取不到了
            client: reqwest::Client::builder()
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap(),
            _handle: handle,
        }
    }

    /// 用一次性 token 换取会话 cookie，返回 cookie 值。
    async fn login(&self) -> String {
        let url = format!("{}/auth/session?t={}", self.base, self.token);
        let resp = self
            .client
            .get(&url)
            .header("Host", format!("127.0.0.1:{}", self.port()))
            .send()
            .await
            .expect("登录请求失败");
        assert!(
            resp.status().is_success() || resp.status().is_redirection(),
            "登录失败: {}",
            resp.status()
        );
        let raw = resp
            .headers()
            .get_all(reqwest::header::SET_COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .find(|v| v.starts_with("linker_session="))
            .expect("未下发会话 cookie")
            .to_string();
        raw.split(';').next().unwrap().to_string()
    }

    fn port(&self) -> u16 {
        self.base.rsplit(':').next().unwrap().parse().unwrap()
    }

    async fn get(&self, cookie: &str, path: &str) -> (u16, Value) {
        let resp = self
            .client
            .get(format!("{}{}", self.base, path))
            .header("Cookie", cookie)
            .header("X-Linker-Request", "1")
            .send()
            .await
            .expect("GET 请求失败");
        let status = resp.status().as_u16();
        let body = resp.json::<Value>().await.unwrap_or(Value::Null);
        (status, body)
    }

    async fn post(&self, cookie: &str, path: &str, body: Value) -> (u16, Value) {
        let resp = self
            .client
            .post(format!("{}{}", self.base, path))
            .header("Cookie", cookie)
            .header("X-Linker-Request", "1")
            .json(&body)
            .send()
            .await
            .expect("POST 请求失败");
        let status = resp.status().as_u16();
        let body = resp.json::<Value>().await.unwrap_or(Value::Null);
        (status, body)
    }

    async fn patch(&self, cookie: &str, path: &str, body: Value) -> (u16, Value) {
        let resp = self
            .client
            .patch(format!("{}{}", self.base, path))
            .header("Cookie", cookie)
            .header("X-Linker-Request", "1")
            .json(&body)
            .send()
            .await
            .expect("PATCH 请求失败");
        let status = resp.status().as_u16();
        let body = resp.json::<Value>().await.unwrap_or(Value::Null);
        (status, body)
    }
}

/// 删除 `.tmp/` 中早于 10 分钟的旧测试目录。
///
/// 测试断言失败会 panic 并跳过收尾代码，遗留目录会一直堆积；每次建新目录前顺手
/// 清掉陈旧的即可收敛。并行测试的目录 mtime 是新的，不会被误删。
fn prune_stale_tmp(base: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    let now = std::time::SystemTime::now();
    for entry in entries.flatten() {
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age.as_secs() > 600);
        if stale {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// 在项目内的 `.tmp/` 下建一个临时目录。
///
/// 显式避开 `%TEMP%`：本机 C 盘空间紧张，所有临时数据都必须留在 D 盘项目目录内。
fn tmp_under_project(prefix: &str) -> std::path::PathBuf {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crate 应有父目录")
        .join(".tmp");
    std::fs::create_dir_all(&base).expect("无法创建 .tmp");
    prune_stale_tmp(&base);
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

/// 建一个合成项目目录（在项目内 `.tmp/`，不写 C 盘）。
fn make_project() -> std::path::PathBuf {
    let root = tmp_under_project("e2e-proj");
    std::fs::create_dir_all(root.join("视觉设定")).unwrap();
    std::fs::create_dir_all(root.join("文字设定")).unwrap();

    std::fs::write(
        root.join("视觉设定/Q版设定.png"),
        b"\x89PNG\r\n\x1a\n-not-a-real-png-but-stable-bytes",
    )
    .unwrap();
    std::fs::write(
        root.join("音视频.mp4"),
        b"fake-video-bytes-for-smoke-test-0123456789",
    )
    .unwrap();
    std::fs::write(
        root.join("文字设定/核心设定.md"),
        "# 核心设定\n\n初版正文。\n".as_bytes(),
    )
    .unwrap();
    root
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn u01_u08_core_flow() {
    let proj = make_project();
    let root = proj.as_path().to_str().unwrap().to_string();
    let h = Harness::start().await;

    // ---- 安全边界：无会话凭据一律 403 ----
    let anon = h
        .client
        .get(format!("{}/api/status", h.base))
        .header("X-Linker-Request", "1")
        .send()
        .await
        .unwrap();
    assert_eq!(anon.status().as_u16(), 403, "无凭据的 API 必须被拒绝");

    // ---- 安全边界：伪造 Host（DNS rebinding）必须被拒绝 ----
    let rebound = h
        .client
        .get(format!("{}/api/status", h.base))
        .header("Host", "evil.example.com")
        .header("X-Linker-Request", "1")
        .send()
        .await
        .unwrap();
    assert_eq!(rebound.status().as_u16(), 403, "伪造 Host 必须被拒绝");

    let cookie = h.login().await;

    // ---- U01：打开已有目录作为项目，原始文件不被搬移/改写 ----
    let before_png = std::fs::read(proj.as_path().join("视觉设定/Q版设定.png")).unwrap();
    let (st, info) = h
        .post(&cookie, "/api/project/open", json!({ "path": root }))
        .await;
    assert_eq!(st, 200, "打开项目失败: {info}");
    assert_eq!(
        info["name"], project_name(proj.as_path()),
        "项目名应取目录名"
    );
    // 管理目录独立创建，原始文件字节不变
    assert!(proj.as_path().join(".linker").is_dir(), ".linker 管理目录未创建");
    assert_eq!(
        std::fs::read(proj.as_path().join("视觉设定/Q版设定.png")).unwrap(),
        before_png,
        "打开项目不得改写原始文件"
    );

    // ---- U02：浏览 ----
    let (st, tree) = h.get(&cookie, "/api/tree?path=").await;
    assert_eq!(st, 200);
    let entries = tree["entries"].as_array().expect("tree.entries 缺失");
    assert!(
        entries.iter().any(|e| e["name"] == "视觉设定"),
        "目录树未列出子目录"
    );
    assert!(
        entries.iter().all(|e| e["name"] != ".linker"),
        "管理目录不得出现在文件树中"
    );

    let (st, listing) = h.get(&cookie, "/api/list?path=%E8%A7%86%E8%A7%89%E8%AE%BE%E5%AE%9A").await;
    assert_eq!(st, 200, "list 失败: {listing}");
    let file_entry = listing["entries"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["name"] == "Q版设定.png"))
        .cloned()
        .expect("列表未包含目标文件");
    let png_id = file_entry["assetId"]
        .as_str()
        .expect("文件未获得 assetId")
        .to_string();

    // ---- U04：显式创建版本 1.0 / 1.1，工作文件哈希不变 ----
    let png_abs = proj.as_path().join("视觉设定/Q版设定.png");
    let before_hash = blake3_of(&png_abs);

    let (st, v1) = h
        .post(
            &cookie,
            &format!("/api/asset/{png_id}/version"),
            json!({ "displayName": "1.0", "note": "初始版本" }),
        )
        .await;
    assert_eq!(st, 200, "创建版本失败: {v1}");
    let v1_id = v1["id"].as_str().expect("版本缺少 id").to_string();
    assert_eq!(
        blake3_of(&png_abs),
        before_hash,
        "保存版本不得改写工作文件"
    );
    assert_eq!(
        v1["objectHash"].as_str().map(|s| s.to_string()),
        Some(before_hash.clone()),
        "版本对象哈希应等于工作文件内容哈希"
    );

    // 改工作文件内容，再存第二个版本
    std::fs::write(&png_abs, b"\x89PNG\r\n\x1a\n-second-revision-bytes").unwrap();
    let (st, v2) = h
        .post(
            &cookie,
            &format!("/api/asset/{png_id}/version"),
            json!({ "displayName": "1.1", "note": "第二版" }),
        )
        .await;
    assert_eq!(st, 200, "第二个版本创建失败: {v2}");
    let v2_id = v2["id"].as_str().unwrap().to_string();
    assert_ne!(v1_id, v2_id, "两个版本必须有独立 id");

    // ---- U04：历史快照内容正确且不可变 ----
    let snap1 = h
        .client
        .get(format!("{}/api/version/{}/content", h.base, v1_id))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(snap1.status().as_u16(), 200);
    let snap1_bytes = snap1.bytes().await.unwrap();
    assert_eq!(
        &snap1_bytes[..],
        b"\x89PNG\r\n\x1a\n-not-a-real-png-but-stable-bytes",
        "v1.0 快照内容与创建时不一致"
    );

    // 查看历史版本绝不改写工作文件
    let after_view_hash = blake3_of(&png_abs);
    assert_eq!(
        after_view_hash,
        blake3_of_raw(b"\x89PNG\r\n\x1a\n-second-revision-bytes"),
        "查看历史版本改动了工作文件"
    );

    // ---- U05：关联（文件级 + 固定版本级）与双向导航 ----
    let (st, md_list) = h.get(&cookie, "/api/list?path=%E6%96%87%E5%AD%97%E8%AE%BE%E5%AE%9A").await;
    assert_eq!(st, 200);
    let md_id = md_list["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["name"] == "核心设定.md")
        .and_then(|e| e["assetId"].as_str())
        .expect("markdown 未获得 assetId")
        .to_string();

    let (st, rel) = h
        .post(
            &cookie,
            "/api/relation",
            json!({
                "source": { "assetId": md_id },
                "target": { "assetId": png_id, "versionId": v1_id },
                "label": "参考"
            }),
        )
        .await;
    assert_eq!(st, 200, "创建关联失败: {rel}");
    let rel_id = rel["id"].as_str().expect("关联缺少 id").to_string();

    // 反向可查：查看 A@1.0 这个具体版本应能看到来自 B 的入边
    let (st, back) = h
        .get(
            &cookie,
            &format!("/api/relation/for?assetId={png_id}&versionId={v1_id}"),
        )
        .await;
    assert_eq!(st, 200, "查询版本关系失败: {back}");
    let incoming = back["in"].as_array().expect("反向关联缺失");
    assert!(
        incoming.iter().any(|r| r["id"] == rel_id.as_str()),
        "查看被关联版本时应看到入边: {back}"
    );

    // ---- U05：Markdown 正文引用索引 ----
    let md_abs = proj.as_path().join("文字设定/核心设定.md");
    std::fs::write(
        &md_abs,
        format!(
            "# 核心设定\n\n引用图片：![Q版设定](../视觉设定/Q版设定.png \"linker:a={png_id} v={v1_id} n=Q版设定\")\n"
        ),
    )
    .unwrap();

    // 外部编辑后必须重扫：BEHAVIOR §4 要求正文引用随外部重扫同步
    let (st, rescan) = h.post(&cookie, "/api/fs/rescan", json!({})).await;
    assert_eq!(st, 200, "重扫失败: {rescan}");

    let (st, refs) = h
        .get(&cookie, &format!("/api/inline/refs?assetId={md_id}"))
        .await;
    assert_eq!(st, 200, "inline/refs 失败: {refs}");
    let out_refs = refs["out"].as_array().expect("inline refs 缺少 out");
    assert!(
        out_refs.iter().any(|r| r["target"]["versionId"] == v1_id.as_str()),
        "外部编辑 Markdown 后重扫，正文中的固定版本引用未被索引: {refs}"
    );

    // ---- U06：固定版本引用不随新版本漂移 ----
    std::fs::write(&png_abs, b"\x89PNG\r\n\x1a\n-third-revision-bytes").unwrap();
    let (st, v3) = h
        .post(
            &cookie,
            &format!("/api/asset/{png_id}/version"),
            json!({ "displayName": "1.2" }),
        )
        .await;
    assert_eq!(st, 200, "第三个版本创建失败: {v3}");

    let (_, refs2) = h
        .get(&cookie, &format!("/api/inline/refs?assetId={md_id}"))
        .await;
    let still_v1 = refs2["out"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["target"]["versionId"] == v1_id.as_str());
    assert!(still_v1, "新增 1.2 后，正文对 1.1 的固定引用发生了漂移");

    // ---- U08：恢复历史版本 ----
    let (st, restored) = h
        .post(
            &cookie,
            &format!("/api/version/{v1_id}/restore"),
            json!({ "onDirty": "overwrite" }),
        )
        .await;
    assert_eq!(st, 200, "恢复历史版本失败: {restored}");
    assert_eq!(
        std::fs::read(&png_abs).unwrap(),
        b"\x89PNG\r\n\x1a\n-not-a-real-png-but-stable-bytes",
        "恢复后工作文件内容应等于 v1.0"
    );
    // 恢复不得删除历史
    let (st, detail) = h.get(&cookie, &format!("/api/asset/{png_id}")).await;
    assert_eq!(st, 200);
    let versions = detail["versions"].as_array().expect("versions 缺失");
    assert_eq!(versions.len(), 3, "恢复操作丢失了历史版本: {detail}");

    // ---- 引用完整性：版本必须属于该 asset ----
    let (st, bad) = h
        .post(
            &cookie,
            "/api/relation",
            json!({
                "source": { "assetId": md_id, "versionId": v1_id },
                "target": { "assetId": png_id }
            }),
        )
        .await;
    assert!(
        st == 409 || st == 400,
        "跨资产错误归属的版本必须被拒绝，实际 HTTP {st}: {bad}"
    );

    // ---- U12：项目可整体迁移（复制后仍可用） ----
    let copy_root = tmp_under_project("e2e-copy").join("迁移后");
    copy_dir_all(proj.as_path(), &copy_root).unwrap();
    let (st, _) = h
        .post(&cookie, "/api/project/open", json!({ "path": copy_root.to_str().unwrap() }))
        .await;
    assert_eq!(st, 200, "迁移后的项目无法打开");
    let (st, d2) = h.get(&cookie, &format!("/api/asset/{png_id}")).await;
    assert_eq!(st, 200, "迁移后资产无法读取");
    assert_eq!(
        d2["versions"].as_array().map(|a| a.len()),
        Some(3),
        "迁移后版本丢失: {d2}"
    );
    // 关联是 png 的入边，两个方向合计应为 1
    let rel_total = d2["relations"]["in"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0)
        + d2["relations"]["out"].as_array().map(|a| a.len()).unwrap_or(0);
    assert_eq!(rel_total, 1, "迁移后关联丢失: {d2}");
    // 正文引用索引也应随项目一起迁移
    let inline_total = d2["inlineRefs"]["in"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0)
        + d2["inlineRefs"]["out"].as_array().map(|a| a.len()).unwrap_or(0);
    assert_eq!(inline_total, 1, "迁移后正文引用索引丢失: {d2}");
}

/// 打开一个合成项目并返回 (hande, cookie, png_id, md_id)。
async fn open_synth_project() -> (Harness, String, String, String) {
    let proj = make_project();
    let root = proj.as_path().to_str().unwrap().to_string();
    let h = Harness::start().await;
    let cookie = h.login().await;
    let (st, info) = h
        .post(&cookie, "/api/project/open", json!({ "path": root }))
        .await;
    assert_eq!(st, 200, "打开项目失败: {info}");

    let (_, listing) = h
        .get(&cookie, "/api/list?path=%E8%A7%86%E8%A7%89%E8%AE%BE%E5%AE%9A")
        .await;
    let png_id = listing["entries"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["name"] == "Q版设定.png"))
        .and_then(|e| e["assetId"].as_str())
        .expect("未找到 png assetId")
        .to_string();

    let (_, text_listing) = h
        .get(&cookie, "/api/list?path=%E6%96%87%E5%AD%97%E8%AE%BE%E5%AE%9A")
        .await;
    let md_id = text_listing["entries"]
        .as_array()
        .and_then(|a| a.iter().find(|e| e["name"] == "核心设定.md"))
        .and_then(|e| e["assetId"].as_str())
        .expect("未找到 md assetId")
        .to_string();

    (h, cookie, png_id, md_id)
}

/// 验收 c：标签颜色服务端校验——#RRGGBB 通过，其它形式 400。
///
/// 同时覆盖 PATCH 的三种语义：缺省不改、null/空串清空、赋值生效。
#[tokio::test]
async fn tag_color_validation_and_patch_semantics() {
    let (h, cookie, png_id, _md_id) = open_synth_project().await;

    let (st, tag) = h.post(&cookie, "/api/tags", json!({ "name": "配色" })).await;
    assert_eq!(st, 200, "创建标签失败: {tag}");
    let tag_id = tag["id"].as_str().expect("标签缺少 id").to_string();
    assert_eq!(tag["color"], Value::Null, "新标签 color 应为 null");

    // ---- 合法：6 位十六进制，大小写不敏感 ----
    for (input, expect) in [("#1a2B3c", "#1A2B3C"), ("#FFFFFF", "#FFFFFF"), ("#000000", "#000000")] {
        let (st, body) = h
            .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": input }))
            .await;
        assert_eq!(st, 200, "颜色 {input} 应被接受，实际 {st}: {body}");
        assert_eq!(body["color"], expect, "颜色应归一化为大写: {body}");
    }

    // 首尾空白先被去掉，再去掉空白后合法的值照常通过（归一化为大写）。
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": "  #abcdef  " }))
        .await;
    assert_eq!(st, 200, "首尾空白应被忽略: {body}");
    assert_eq!(body["color"], "#ABCDEF", "应归一化为 #ABCDEF: {body}");

    // ---- 非法：一律 400，且不得改动已存颜色 ----
    for bad in ["red", "#GGG", "#12345", "#1234567", "123456", "#12 345", "#"] {
        let (st, body) = h
            .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": bad }))
            .await;
        assert_eq!(st, 400, "非法颜色 {bad:?} 必须被拒（400），实际 {st}: {body}");
        assert_eq!(body["code"], "bad_request", "错误码应为 bad_request: {body}");
    }
    let (_, tags) = h.get(&cookie, "/api/tags").await;
    let cur = tags
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["id"] == tag_id.as_str())
        .expect("标签消失");
    assert_eq!(cur["color"], "#ABCDEF", "非法输入不得改动已存颜色: {cur}");

    // ---- 缺省字段 = 不改 ----
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({}))
        .await;
    assert_eq!(st, 200, "空 body 应表示不改: {body}");
    assert_eq!(body["color"], "#ABCDEF", "缺省 color 不得清空: {body}");
    assert_eq!(body["name"], "配色", "缺省 name 不得改动: {body}");

    // ---- 改名 ----
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "name": "主配色" }))
        .await;
    assert_eq!(st, 200, "改名失败: {body}");
    assert_eq!(body["name"], "主配色");
    assert_eq!(body["color"], "#ABCDEF", "改名不得清空颜色: {body}");

    // 改名成已存在的名字 → 409
    let (st, _) = h.post(&cookie, "/api/tags", json!({ "name": "占位" })).await;
    assert_eq!(st, 200);
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "name": "占位" }))
        .await;
    assert_eq!(st, 409, "重名改名必须 409，实际 {st}: {body}");

    // 空名 → 400
    let (st, _) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "name": "   " }))
        .await;
    assert_eq!(st, 400, "空标签名必须 400");

    // ---- color: null 清空；color: "" 也清空 ----
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": Value::Null }))
        .await;
    assert_eq!(st, 200, "color:null 应清空颜色: {body}");
    assert_eq!(body["color"], Value::Null, "color:null 应清空: {body}");

    let (st, _) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": "#00FF00" }))
        .await;
    assert_eq!(st, 200);
    let (st, body) = h
        .patch(&cookie, &format!("/api/tags/{tag_id}"), json!({ "color": "" }))
        .await;
    assert_eq!(st, 200, "color:\"\" 应清空颜色: {body}");
    assert_eq!(body["color"], Value::Null, "空串应清空颜色: {body}");

    // 不存在的标签 → 404
    let (st, _) = h
        .patch(&cookie, "/api/tags/does-not-exist", json!({ "color": "#FFFFFF" }))
        .await;
    assert_eq!(st, 404, "不存在的标签应 404");

    // 资产标签列表里也要带上 color
    let (st, _) = h
        .post(&cookie, "/api/tags", json!({ "name": "带色" }))
        .await;
    assert_eq!(st, 200);
    let (_, tags2) = h.get(&cookie, "/api/tags").await;
    let colored_id = tags2
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "带色")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_string();
    let (st, _) = h
        .patch(&cookie, &format!("/api/tags/{colored_id}"), json!({ "color": "#ABCDEF" }))
        .await;
    assert_eq!(st, 200);
    let resp = h
        .client
        .put(format!("{}/api/asset/{}/tags", h.base, png_id))
        .header("Cookie", &cookie)
        .header("X-Linker-Request", "1")
        .json(&json!({ "tags": ["带色"] }))
        .send()
        .await
        .unwrap();
    assert!(resp.status().is_success(), "设置资产标签失败");
    let asset_tags = resp.json::<Value>().await.unwrap();
    assert_eq!(
        asset_tags.as_array().unwrap()[0]["color"],
        "#ABCDEF",
        "资产标签列表必须带 color: {asset_tags}"
    );
}

/// 批量端点：单项失败不影响其它项（不做全或无）。
#[tokio::test]
async fn batch_endpoints_are_per_item() {
    let (h, cookie, png_id, md_id) = open_synth_project().await;
    let missing = "00000000-0000-0000-0000-000000000000";

    // ---- enable-versioning：好资产成功，坏资产计入 failed ----
    let (st, body) = h
        .post(
            &cookie,
            "/api/batch/enable-versioning",
            json!({ "assetIds": [png_id, missing, md_id] }),
        )
        .await;
    assert_eq!(st, 200, "批量启用版本管理失败: {body}");
    let ok: Vec<&str> = body["ok"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert!(ok.contains(&png_id.as_str()), "合法资产应成功: {body}");
    assert!(ok.contains(&md_id.as_str()), "合法资产应成功: {body}");
    let failed = body["failed"].as_array().expect("failed 缺失");
    assert_eq!(failed.len(), 1, "只有一个资产应失败: {body}");
    assert_eq!(failed[0]["assetId"], missing);
    assert_eq!(failed[0]["code"], "not_found", "失败项应带 not_found: {body}");
    assert!(
        failed[0]["message"].as_str().map(|s| !s.is_empty()).unwrap_or(false),
        "失败项应带可读消息: {body}"
    );

    // 成功项的副作用真的发生了
    let (st, detail) = h.get(&cookie, &format!("/api/asset/{png_id}")).await;
    assert_eq!(st, 200);
    assert_eq!(detail["versioned"], true, "批量启用后资产应已启用版本管理: {detail}");

    // ---- 空 assetIds 直接返回空结果，不报错 ----
    let (st, body) = h
        .post(&cookie, "/api/batch/enable-versioning", json!({ "assetIds": [] }))
        .await;
    assert_eq!(st, 200, "空列表不应报错: {body}");
    assert_eq!(body["ok"].as_array().map(|a| a.len()), Some(0));
    assert_eq!(body["failed"].as_array().map(|a| a.len()), Some(0));

    // ---- batch/tags：add + remove 逐项生效 ----
    let st = h
        .client
        .put(format!("{}/api/asset/{}/tags", h.base, png_id))
        .header("Cookie", &cookie)
        .header("X-Linker-Request", "1")
        .json(&json!({ "tags": ["旧标签"] }))
        .send()
        .await
        .unwrap()
        .status()
        .as_u16();
    assert_eq!(st, 200);

    let (st, body) = h
        .post(
            &cookie,
            "/api/batch/tags",
            json!({
                "assetIds": [png_id, missing],
                "add": ["新标签"],
                "remove": ["旧标签"]
            }),
        )
        .await;
    assert_eq!(st, 200, "批量改标签失败: {body}");
    let ok: Vec<&str> = body["ok"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
    assert_eq!(ok, vec![png_id.as_str()], "只应有合法资产成功: {body}");
    let failed = body["failed"].as_array().expect("failed 缺失");
    assert_eq!(failed.len(), 1, "不存在的资产应失败: {body}");
    assert_eq!(failed[0]["code"], "not_found");

    let (_, detail) = h.get(&cookie, &format!("/api/asset/{png_id}")).await;
    let names: Vec<&str> = detail["tags"]
        .as_array()
        .expect("tags 缺失")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"新标签"), "add 未生效: {detail}");
    assert!(!names.contains(&"旧标签"), "remove 未生效: {detail}");

    // remove 不存在的标签名是幂等的，不算失败
    let (st, body) = h
        .post(
            &cookie,
            "/api/batch/tags",
            json!({ "assetIds": [png_id], "remove": ["从未存在"] }),
        )
        .await;
    assert_eq!(st, 200);
    assert_eq!(body["ok"].as_array().map(|a| a.len()), Some(1), "移除不存在的标签应算成功: {body}");
}

/// 项目名应与目录名一致。
fn project_name(p: &std::path::Path) -> String {
    p.file_name()
        .and_then(|s| s.to_str())
        .unwrap_or_default()
        .to_string()
}

fn blake3_of(p: &std::path::Path) -> String {
    let bytes = std::fs::read(p).unwrap();
    blake3_of_raw(&bytes)
}

fn blake3_of_raw(b: &[u8]) -> String {
    blake3::hash(b).to_hex().to_string()
}

fn copy_dir_all(src: &std::path::Path, dst: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let target = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}
