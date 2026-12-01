//! 宿主能力接口。桌面窗口注入真实实现（系统对话框/外部打开）；
//! 纯服务模式注入 `NullProvider`，让 API 在不具备 GUI 时仍可运行且行为明确。

use crate::error::{AppError, Result};
use std::path::{Path, PathBuf};

/// 桌面/宿主能力。所有方法必须是非阻塞的或在内部自行处理阻塞。
pub trait ProjectProvider: Send + Sync {
    /// 弹出系统「选择文件夹」对话框。用户取消返回 Ok(None)。
    fn pick_directory(&self) -> Result<Option<PathBuf>>;

    /// 用系统默认程序打开文件/目录。
    fn open_external(&self, path: &Path) -> Result<()>;

    /// 在系统文件管理器中定位文件（失败时可回退到打开父目录）。
    fn reveal(&self, path: &Path) -> Result<()>;
}

/// 无 GUI 环境下的实现：明确报「不支持」，不假装成功。
pub struct NullProvider;

impl ProjectProvider for NullProvider {
    fn pick_directory(&self) -> Result<Option<PathBuf>> {
        Err(AppError::unsupported(
            "当前运行模式没有桌面窗口，请在桌面窗口中打开项目",
        ))
    }

    fn open_external(&self, _path: &Path) -> Result<()> {
        Err(AppError::unsupported("当前运行模式不支持外部打开"))
    }

    fn reveal(&self, _path: &Path) -> Result<()> {
        Err(AppError::unsupported("当前运行模式不支持在文件夹中显示"))
    }
}

/// 真实实现：使用 `rfd` 与 `open`。
///
/// `rfd` 的对话框必须在主线程/原生事件循环可用时调用；在 Web 处理线程直接调用
/// 可能阻塞请求。因此这里把对话框请求转发到桌面窗口线程（见 `DesktopBridge`），
/// 该结构体是窗口线程与 HTTP 线程之间的信箱。
pub struct NativeProvider {
    bridge: std::sync::Arc<DesktopBridge>,
}

impl NativeProvider {
    pub fn new(bridge: std::sync::Arc<DesktopBridge>) -> Self {
        Self { bridge }
    }
}

/// 窗口线程与 HTTP 线程之间的请求信箱。
#[derive(Default)]
pub struct DesktopBridge {
    /// 打开浏览器请求（由窗口线程执行，保证在 UI 线程）
    pub open_browser_url: std::sync::Mutex<Option<String>>,
    /// 对话框请求与回执
    pick: std::sync::Mutex<Option<std::sync::mpsc::Sender<Option<PathBuf>>>>,
    /// 外部打开请求队列（窗口线程无需参与，直接执行）
    pub exit_requested: std::sync::atomic::AtomicBool,
}

impl DesktopBridge {
    /// 请求窗口线程弹出目录选择对话框。由窗口线程轮询 `take_pick_request`。
    pub fn request_pick(
        &self,
    ) -> Result<std::sync::mpsc::Receiver<Option<PathBuf>>> {
        let (tx, rx) = std::sync::mpsc::channel();
        *self.pick.lock().unwrap_or_else(|e| e.into_inner()) = Some(tx);
        Ok(rx)
    }

    /// 窗口线程取出待处理的对话框请求。
    pub fn take_pick_request(
        &self,
    ) -> Option<std::sync::mpsc::Sender<Option<PathBuf>>> {
        self.pick.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl ProjectProvider for NativeProvider {
    fn pick_directory(&self) -> Result<Option<PathBuf>> {
        let rx = self.bridge.request_pick()?;
        // 等待窗口线程处理，最多 120 秒（用户可能思考很久）
        match rx.recv_timeout(std::time::Duration::from_secs(120)) {
            Ok(p) => Ok(p),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                Err(AppError::conflict("目录选择超时"))
            }
            Err(_) => Err(AppError::internal("桌面窗口未响应目录选择请求")),
        }
    }

    fn open_external(&self, path: &Path) -> Result<()> {
        open::that(path).map_err(|e| AppError::internal(format!("无法调用系统默认程序: {e}")))
    }

    fn reveal(&self, path: &Path) -> Result<()> {
        // 尽量定位到文件本身；失败时打开父目录
        #[cfg(windows)]
        {
            let arg = if path.is_dir() {
                path.to_path_buf()
            } else {
                path.to_path_buf()
            };
            let target = if arg.is_dir() {
                arg
            } else {
                arg.parent().map(|p| p.to_path_buf()).unwrap_or(arg)
            };
            open::that(&target)
                .map_err(|e| AppError::internal(format!("无法打开文件管理器: {e}")))
        }
        #[cfg(not(windows))]
        {
            let target = if path.is_dir() {
                path.to_path_buf()
            } else {
                path.parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| path.to_path_buf())
            };
            open::that(&target).map_err(|e| AppError::internal(format!("{e}")))
        }
    }
}
