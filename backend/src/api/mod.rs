//! HTTP API：路由、处理函数、应用状态。
//!
//! 所有阻塞型工作（SQLite、文件哈希、缩略图）都通过 `spawn_blocking` 执行，
//! 不阻塞 tokio 运行时。

pub mod files;
pub mod handlers;
pub mod security;

use crate::error::{AppError, Result};
use crate::project::Project;
use crate::provider::ProjectProvider;
use axum::{
    routing::{delete, get, patch, post, put},
    Router,
};
use std::sync::{Arc, RwLock};

/// 应用运行状态（服务端口、会话、当前项目）。
pub struct AppState {
    pub auth: security::Auth,
    pub version: String,
    pub port: u16,
    /// 当前项目（MVP 单活动项目）。读写都要在服务端串行化。
    pub project: RwLock<Option<Arc<Project>>>,
    /// 桌面窗口能力（目录选择、外部打开）由宿主注入，纯服务模式为空实现。
    pub ui: Arc<dyn ProjectProvider>,
    /// 全局面板：关闭前确认未保存编辑
    pub shutdown: tokio::sync::Notify,
}

impl AppState {
    pub fn project(&self) -> Result<Arc<Project>> {
        self.project
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .ok_or_else(|| AppError::not_found("尚未打开项目"))
    }

    pub fn project_opt(&self) -> Option<Arc<Project>> {
        self.project
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub fn set_project(&self, p: Option<Arc<Project>>) {
        *self.project.write().unwrap_or_else(|e| e.into_inner()) = p;
    }
}

/// 构建完整路由。
pub fn router(state: Arc<AppState>) -> Router {
    let api = Router::new()
        // 项目
        .route("/api/status", get(handlers::status))
        .route("/api/project", get(handlers::project_info))
        .route("/api/project/open", post(handlers::project_open))
        .route("/api/project/pick", post(handlers::project_pick))
        .route("/api/project/close", post(handlers::project_close))
        .route("/api/project/recent", get(handlers::project_recent))
        .route("/api/project/integrity", get(handlers::project_integrity))
        .route(
            "/api/project/integrity/cleanup",
            post(handlers::project_integrity_cleanup),
        )
        // 浏览
        .route("/api/tree", get(handlers::tree))
        .route("/api/list", get(handlers::list))
        .route("/api/assets", get(handlers::assets))
        .route("/api/asset/:id", get(handlers::asset_detail))
        .route("/api/search", get(handlers::search))
        // 文件操作
        .route("/api/fs/mkdir", post(handlers::fs_mkdir))
        .route("/api/fs/rename", post(handlers::fs_rename))
        .route("/api/fs/move", post(handlers::fs_move))
        .route("/api/fs/copy", post(handlers::fs_copy))
        .route("/api/fs/delete", post(handlers::fs_delete))
        .route("/api/fs/import", post(handlers::fs_import))
        .route("/api/fs/open-external", post(handlers::fs_open_external))
        .route("/api/fs/reveal", post(handlers::fs_reveal))
        .route("/api/fs/rescan", post(handlers::fs_rescan))
        // 版本
        .route("/api/asset/:id/version", post(handlers::version_create))
        .route(
            "/api/asset/:id/version/from-file",
            post(handlers::version_from_file),
        )
        .route(
            "/api/asset/:id/enable-versioning",
            post(handlers::enable_versioning),
        )
        .route("/api/asset/:id/rebind", post(handlers::asset_rebind))
        .route(
            "/api/asset/:id/dismiss-rebind",
            post(handlers::asset_dismiss_rebind),
        )
        .route("/api/asset/:id/tags", put(handlers::asset_set_tags))
        .route("/api/version/:id", get(handlers::version_get))
        .route("/api/version/:id", patch(handlers::version_patch))
        .route("/api/version/:id", delete(handlers::version_delete))
        .route("/api/version/:id/content", get(handlers::version_content))
        .route("/api/version/:id/download", get(handlers::version_download))
        .route("/api/version/:id/restore", post(handlers::version_restore))
        // 关联
        .route("/api/relation", post(handlers::relation_create))
        .route("/api/relation/:id", patch(handlers::relation_patch))
        .route("/api/relation/:id", delete(handlers::relation_delete))
        .route("/api/relation/for", get(handlers::relation_for))
        .route("/api/graph", get(handlers::graph))
        // 标签
        .route("/api/tags", get(handlers::tags_list))
        .route("/api/tags", post(handlers::tag_create))
        .route("/api/tags/:id", patch(handlers::tag_patch))
        .route("/api/tags/:id", delete(handlers::tag_delete))
        // 批量操作（逐项执行，非全或无；见 docs/API.md §7b）
        .route(
            "/api/batch/enable-versioning",
            post(handlers::batch_enable_versioning),
        )
        .route("/api/batch/tags", post(handlers::batch_tags))
        // 媒体与缩略图
        .route("/api/media/asset/:id", get(handlers::media_asset))
        .route("/api/media/version/:id", get(handlers::media_version))
        .route("/api/thumb/asset/:id", get(handlers::thumb_asset))
        .route("/api/thumb/warm", post(handlers::thumb_warm))
        // 编辑
        .route("/api/edit/:assetId", get(handlers::edit_open))
        .route("/api/edit/:assetId/save", post(handlers::edit_save))
        .route("/api/edit/:assetId/heartbeat", post(handlers::edit_heartbeat))
        .route("/api/edit/:assetId/close", post(handlers::edit_close))
        .route("/api/edit/sessions", get(handlers::edit_sessions))
        // 正文引用
        .route("/api/inline/refs", get(handlers::inline_refs))
        .route("/api/inline/resolve", post(handlers::inline_resolve))
        // 事件
        .route("/api/events", get(handlers::events));

    Router::new()
        .route("/health", get(handlers::health))
        .route("/auth/session", get(handlers::auth_session))
        .merge(api)
        .fallback(handlers::spa_fallback)
        .with_state(state.clone())
        .layer(axum::middleware::from_fn_with_state(
            state,
            security::guard,
        ))
}

/// 把阻塞型闭包放到 blocking 线程池执行。
pub async fn blocking<F, T>(f: F) -> Result<T>
where
    F: FnOnce() -> Result<T> + Send + 'static,
    T: Send + 'static,
{
    match tokio::task::spawn_blocking(f).await {
        Ok(r) => r,
        Err(e) => Err(AppError::internal(format!("工作线程异常: {e}"))),
    }
}
