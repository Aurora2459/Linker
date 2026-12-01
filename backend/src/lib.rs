//! Linker 库入口：模块组织与对外接口（供 `main.rs` 与集成测试共用）。

pub mod api;
pub mod config;
pub mod desktop;
pub mod error;
pub mod meta;
pub mod model;
pub mod paths;
pub mod project;
pub mod provider;
pub mod thumb;
pub mod version;
pub mod watch;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 启动结果：实际监听端口与服务任务句柄
pub struct ServerHandle {
    pub port: u16,
    pub token: String,
    pub shutdown: tokio::sync::oneshot::Sender<()>,
    pub join: tokio::task::JoinHandle<()>,
}

impl ServerHandle {
    /// 供桌面窗口/浏览器使用的入口 URL（携带一次性 token）
    pub fn entry_url(&self) -> String {
        format!("http://127.0.0.1:{}/auth/session?t={}", self.port, self.token)
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

/// 在 loopback 上启动 HTTP 服务。`preferred_port=0` 表示自动分配。
pub async fn start_server(
    state: std::sync::Arc<api::AppState>,
    preferred_port: u16,
) -> crate::error::Result<ServerHandle> {
    use crate::error::AppError;
    let addr = if preferred_port == 0 {
        "127.0.0.1:0".to_string()
    } else {
        format!("127.0.0.1:{preferred_port}")
    };
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .map_err(|e| AppError::conflict(format!("端口绑定失败（{addr}）: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| AppError::internal(format!("无法获取监听端口: {e}")))?
        .port();

    // 端口确定后重建 Auth（Host 白名单依赖端口）
    let auth = api::security::Auth::new(port);
    let token = auth.token.clone();
    // 用新 auth 替换（AppState.auth 是普通字段，需在启动前构造）
    let state = rebuild_with_port(state, port, auth);

    let router = api::router(state);
    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
    let join = tokio::spawn(async move {
        let svc = router.into_make_service();
        let server = axum::serve(listener, svc).with_graceful_shutdown(async {
            let _ = rx.await;
        });
        if let Err(e) = server.await {
            tracing::error!(error = %e, "HTTP 服务异常结束");
        }
        tracing::info!("HTTP 服务已停止");
    });

    Ok(ServerHandle {
        port,
        token,
        shutdown: tx,
        join,
    })
}

fn rebuild_with_port(
    state: std::sync::Arc<api::AppState>,
    port: u16,
    auth: api::security::Auth,
) -> std::sync::Arc<api::AppState> {
    std::sync::Arc::new(api::AppState {
        auth,
        version: state.version.clone(),
        port,
        project: std::sync::RwLock::new(state.project_opt()),
        ui: state.ui.clone(),
        shutdown: tokio::sync::Notify::new(),
    })
}
