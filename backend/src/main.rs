//! Linker 入口：单实例 → 日志 → 启动服务 → 控制窗口。
//!
//! 生命周期（BEHAVIOR §6）：窗口存在即服务存在；关窗即完全退出，
//! 不隐藏到托盘、不常驻后台。退出前若有未保存编辑会先确认。

// GUI 程序不分配控制台窗口。缺少这行时 Windows 会先开一个黑色 conhost 窗口，
// 对有桌面控制窗应用来说纯属噪音（docs/UI.md §5）。
#![windows_subsystem = "windows"]



use linker::api::{security::Auth, AppState};
use linker::desktop;
use linker::error::Result;
use linker::provider::{DesktopBridge, NativeProvider};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;

fn main() {
    // 无控制台黑框：Windows 下以 windows 子系统构建（见 build.rs / Cargo 配置）
    let code = match run() {
        Ok(()) => 0,
        Err(e) => {
            show_fatal(&format!("{e}"));
            1
        }
    };
    std::process::exit(code);
}

fn run() -> Result<()> {
    init_logging()?;

    // 单实例检测：第二个实例直接提示并退出，不开第二个服务
    let lock = match linker::config::InstanceLock::acquire() {
        Ok(l) => l,
        Err(e) => {
            show_fatal(
                "Linker 已经在运行。\n\n请查看已打开的控制窗口；若找不到窗口，\
                 请在任务管理器中结束残留的 linker.exe 后重试。",
            );
            return Err(e);
        }
    };
    tracing::info!(pid = std::process::id(), lock = %lock.path().display(), "启动 Linker");

    // 运行时
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2) // 单用户本地应用，2 线程足够
        .enable_all()
        .build()
        .map_err(|e| linker::error::AppError::internal(format!("运行时创建失败: {e}")))?;

    let shared = Arc::new(desktop::SharedState::default());
    *shared.log_path.lock().unwrap() = linker::config::logs_dir()
        .join("linker.log")
        .to_str()
        .map(|s| s.to_string());

    let bridge = Arc::new(DesktopBridge::default());

    // 在后台线程启动 HTTP 服务（端口自动分配）
    let (url_tx, url_rx) = std::sync::mpsc::channel::<std::result::Result<(u16, String), String>>();
    let shared_srv = shared.clone();
    let bridge_srv = bridge.clone();
    let rt_handle = rt.handle().clone();
    let server_thread = std::thread::Builder::new()
        .name("linker-server".into())
        .spawn(move || {
            let res = rt_handle.block_on(async move {
                let auth = Auth::new(0); // 端口未知，占位；start_server 内部会重建
                let state = Arc::new(AppState {
                    auth,
                    version: linker::VERSION.to_string(),
                    port: 0,
                    project: std::sync::RwLock::new(None),
                    ui: Arc::new(NativeProvider::new(bridge_srv)) as Arc<dyn linker::provider::ProjectProvider>,
                    shutdown: tokio::sync::Notify::new(),
                });
                linker::start_server(state, 0).await
            });
            match res {
                Ok(handle) => {
                    let url = handle.entry_url();
                    let port = handle.port;
                    // 仅调试构建：把入口 URL 写到数据目录，供自动化 UI 测试取用。
                    // release 构建里这段代码不存在，发布物的 token 仍然只存在于内存。
                    #[cfg(debug_assertions)]
                    {
                        let dir = linker::config::appdata_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::fs::write(dir.join("entry-url.txt"), &url);
                    }
                    shared_srv.set_running(port, url.clone());
                    let _ = url_tx.send(Ok((port, url)));
                    tracing::info!(port, "服务已就绪");
                    // 保持运行时存活直到窗口请求退出
                    loop {
                        if shared_srv.exiting() {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(150));
                    }
                    let _ = handle.shutdown.send(());
                    let _ = rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(5), handle.join).await });
                    // 运行时装在此线程末尾；drop 时释放
                    drop(rt);
                }
                Err(e) => {
                    tracing::error!(error = %e, "服务启动失败");
                    shared_srv.set_error(format!("{e}"));
                    let _ = url_tx.send(Err(format!("{e}")));
                }
            }
        })
        .map_err(|e| linker::error::AppError::internal(format!("无法创建服务线程: {e}")))?;

    // 等服务启动结果（最多 20 秒），再显示窗口 —— 保证窗口里的状态是真实的
    let startup = url_rx.recv_timeout(std::time::Duration::from_secs(20));
    match &startup {
        Ok(Ok((port, _))) => {
            tracing::info!(port, "启动成功");
        }
        Ok(Err(msg)) => tracing::error!(%msg, "启动失败"),
        Err(_) => {
            shared.set_error("服务启动超时".into());
            tracing::error!("服务启动超时");
        }
    }

    // 控制窗口（阻塞到关闭）
    let shared_ui = shared.clone();
    let on_exit = {
        let shared = shared_ui.clone();
        Box::new(move || {
            tracing::info!("请求退出");
            shared.request_exit();
        }) as Box<dyn Fn() + Send + Sync>
    };
    let ui_result = desktop::run(shared_ui.clone(), bridge.clone(), on_exit);

    // 窗口关闭 ⇒ 完全退出
    shared.request_exit();
    shared.set_state(desktop::ServiceState::Stopping);
    // 给服务线程一点时间优雅关闭
    let _ = server_thread.join();
    shared.set_state(desktop::ServiceState::Stopped);
    tracing::info!("已退出");

    ui_result
}

fn init_logging() -> Result<()> {
    let dir = linker::config::logs_dir();
    std::fs::create_dir_all(&dir)?;
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("linker.log"))
        .map_err(|e| linker::error::AppError::internal(format!("无法打开日志文件: {e}")))?;

    let filter = EnvFilter::try_from_env("LINKER_LOG")
        .unwrap_or_else(|_| EnvFilter::new("info,linker=debug"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::sync::Mutex::new(file))
        .with_ansi(false)
        .with_target(true)
        .init();
    Ok(())
}

/// 无控制台时用系统消息框展示致命错误，绝不静默失败。
fn show_fatal(msg: &str) {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "user32")]
        extern "system" {
            fn MessageBoxW(hwnd: *mut std::ffi::c_void, text: *const u16, caption: *const u16, utype: u32) -> i32;
        }
        let to_wide = |s: &str| -> Vec<u16> {
            OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
        };
        let t = to_wide(msg);
        let c = to_wide("Linker");
        unsafe {
            MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), 0x00000010);
        }
    }
    #[cfg(not(windows))]
    {
        eprintln!("Linker: {msg}");
    }
    // 同时写日志
    tracing::error!("致命错误: {msg}");
}
