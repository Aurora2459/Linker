//! 桌面控制窗口（UI.md §5）。
//!
//! 职责严格限定为：显示真实服务状态、打开 WebUI、查看日志、退出。
//! 不实现任何业务界面（业务全在浏览器 WebUI 中）。

use crate::error::Result;
use crate::provider::DesktopBridge;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServiceState {
    Starting,
    Running,
    Stopping,
    Stopped,
    Error,
}

impl ServiceState {
    fn code(self) -> u8 {
        match self {
            Self::Starting => 0,
            Self::Running => 1,
            Self::Stopping => 2,
            Self::Stopped => 3,
            Self::Error => 4,
        }
    }
    fn from(code: u8) -> Self {
        match code {
            0 => Self::Starting,
            1 => Self::Running,
            2 => Self::Stopping,
            3 => Self::Stopped,
            _ => Self::Error,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Starting => "服务正在启动…",
            Self::Running => "服务正在运行",
            Self::Stopping => "服务正在停止…",
            Self::Stopped => "服务已停止",
            Self::Error => "启动失败",
        }
    }
    pub fn dot_color(self) -> eframe::egui::Color32 {
        use eframe::egui::Color32;
        match self {
            Self::Starting => Color32::from_rgb(230, 180, 60),
            Self::Running => Color32::from_rgb(60, 180, 100),
            Self::Stopping => Color32::from_rgb(230, 180, 60),
            Self::Stopped => Color32::from_rgb(150, 150, 150),
            Self::Error => Color32::from_rgb(220, 80, 80),
        }
    }
}

/// 窗口与后台线程共享的运行状态。
pub struct SharedState {
    pub state: AtomicU8,
    pub port: Mutex<Option<u16>>,
    pub entry_url: Mutex<Option<String>>,
    pub error: Mutex<Option<String>>,
    pub exit_requested: AtomicBool,
    pub log_path: Mutex<Option<String>>,
    /// 请求窗口线程执行的待办（打开浏览器）
    pub open_browser: Mutex<Option<String>>,
}

impl Default for SharedState {
    fn default() -> Self {
        Self {
            state: AtomicU8::new(ServiceState::Starting.code()),
            port: Mutex::new(None),
            entry_url: Mutex::new(None),
            error: Mutex::new(None),
            exit_requested: AtomicBool::new(false),
            log_path: Mutex::new(None),
            open_browser: Mutex::new(None),
        }
    }
}

impl SharedState {
    pub fn set_state(&self, s: ServiceState) {
        self.state.store(s.code(), Ordering::SeqCst);
    }
    pub fn get_state(&self) -> ServiceState {
        ServiceState::from(self.state.load(Ordering::SeqCst))
    }
    pub fn set_running(&self, port: u16, url: String) {
        *self.port.lock().unwrap_or_else(|e| e.into_inner()) = Some(port);
        *self.entry_url.lock().unwrap_or_else(|e| e.into_inner()) = Some(url);
        self.set_state(ServiceState::Running);
    }
    pub fn set_error(&self, msg: String) {
        *self.error.lock().unwrap_or_else(|e| e.into_inner()) = Some(msg);
        self.set_state(ServiceState::Error);
    }
    pub fn request_exit(&self) {
        self.exit_requested.store(true, Ordering::SeqCst);
    }
    pub fn exiting(&self) -> bool {
        self.exit_requested.load(Ordering::SeqCst)
    }
}

/// 运行控制窗口（阻塞直到窗口关闭）。
pub fn run(
    shared: Arc<SharedState>,
    bridge: Arc<DesktopBridge>,
    on_exit: Box<dyn Fn() + Send + Sync>,
) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([380.0, 260.0])
            .with_min_inner_size([340.0, 230.0])
            .with_resizable(true)
            .with_title("Linker"),
        ..Default::default()
    };

    let on_exit = Arc::new(on_exit);
    eframe::run_native(
        "Linker",
        options,
        Box::new(move |cc| {
            configure_fonts(&cc.egui_ctx);
            Ok(Box::new(ControlWindow {
                shared,
                bridge,
                on_exit,
                closing: false,
            }))
        }),
    )
    .map_err(|e| crate::error::AppError::internal(format!("控制窗口启动失败: {e}")))
}

/// 配置中文字体：从系统字体目录加载，避免界面出现方块。
fn configure_fonts(ctx: &eframe::egui::Context) {
    use eframe::egui::{FontData, FontDefinitions, FontFamily};
    let mut fonts = FontDefinitions::default();
    let candidates: &[&str] = &[
        "C:/Windows/Fonts/msyh.ttc",
        "C:/Windows/Fonts/msyhl.ttc",
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/simsun.ttc",
        "C:/Windows/Fonts/segoeui.ttf",
        "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
        "/System/Library/Fonts/PingFang.ttc",
    ];
    for (i, path) in candidates.iter().enumerate() {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("sys-font-{i}");
            fonts
                .font_data
                .insert(name.clone(), FontData::from_owned(bytes));
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, name.clone());
            fonts
                .families
                .entry(FontFamily::Monospace)
                .or_default()
                .push(name);
            break;
        }
    }
    ctx.set_fonts(fonts);
}

struct ControlWindow {
    shared: Arc<SharedState>,
    bridge: Arc<DesktopBridge>,
    on_exit: Arc<Box<dyn Fn() + Send + Sync>>,
    closing: bool,
}

impl eframe::App for ControlWindow {
    fn update(&mut self, ctx: &eframe::egui::Context, _frame: &mut eframe::Frame) {
        use eframe::egui::{self, Color32, RichText};

        // 窗口关闭（点击 ×）⇒ 完全退出，不隐藏到托盘
        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            self.closing = true;
            self.shared.set_state(ServiceState::Stopping);
            (self.on_exit)();
        }

        // 处理「打开浏览器」请求（必须在 UI 线程内由窗口进程执行）
        {
            let mut ob = self.shared.open_browser.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(url) = ob.take() {
                if let Err(e) = open::that(&url) {
                    tracing::warn!(error = %e, "无法打开默认浏览器");
                }
            }
        }

        // 处理目录选择请求（rfd 在主线程更可靠）
        if let Some(tx) = self.bridge.take_pick_request() {
            let picked = rfd::FileDialog::new()
                .set_title("选择或创建项目目录")
                .pick_folder();
            let _ = tx.send(picked);
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.heading(RichText::new("Linker").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(format!("v{}", crate::VERSION)).weak().small());
                });
            });
            ui.add_space(10.0);

            let state = self.shared.get_state();
            ui.horizontal(|ui| {
                // 状态圆点
                let (rect, _) = ui.allocate_exact_size(
                    egui::vec2(12.0, 12.0),
                    egui::Sense::hover(),
                );
                ui.painter().circle_filled(rect.center(), 5.5, state.dot_color());
                ui.add_space(4.0);
                ui.label(RichText::new(state.label()).size(15.0).color(
                    if state == ServiceState::Error {
                        Color32::from_rgb(220, 80, 80)
                    } else {
                        ui.visuals().text_color()
                    },
                ));
            });

            ui.add_space(6.0);

            // 真实端口
            let port = *self.shared.port.lock().unwrap_or_else(|e| e.into_inner());
            match port {
                Some(p) => {
                    ui.label(
                        RichText::new(format!("127.0.0.1:{p}"))
                            .monospace()
                            .size(13.0)
                            .weak(),
                    );
                }
                None => {
                    ui.label(RichText::new("—").monospace().weak());
                }
            }

            // 错误信息真实展示
            if let Some(err) = self
                .shared
                .error
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
            {
                ui.add_space(6.0);
                egui::Frame::none()
                    .fill(Color32::from_rgb(60, 28, 28))
                    .rounding(4.0)
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(err)
                                .color(Color32::from_rgb(255, 170, 170))
                                .size(12.0),
                        );
                    });
            }

            ui.add_space(12.0);
            ui.separator();
            ui.add_space(10.0);

            let running = state == ServiceState::Running;
            ui.horizontal(|ui| {
                let btn = ui.add_enabled(
                    running,
                    egui::Button::new(RichText::new("打开 WebUI").size(14.0))
                        .min_size(egui::vec2(150.0, 30.0)),
                );
                if btn.clicked() {
                    let url = self
                        .shared
                        .entry_url
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone();
                    if let Some(u) = url {
                        if let Err(e) = open::that(&u) {
                            tracing::warn!(error = %e, "无法打开默认浏览器");
                        }
                    }
                }

                let log_btn = ui.add(
                    egui::Button::new(RichText::new("查看日志").size(14.0))
                        .min_size(egui::vec2(90.0, 30.0)),
                );
                if log_btn.clicked() {
                    if let Some(p) = self
                        .shared
                        .log_path
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .clone()
                    {
                        // 日志目录优先用系统方式打开
                        let path = std::path::PathBuf::from(p);
                        let target = path.parent().map(|x| x.to_path_buf()).unwrap_or(path);
                        let _ = open::that(target);
                    }
                }
            });

            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let quit = ui.add(
                    egui::Button::new(RichText::new("退出").size(14.0))
                        .min_size(egui::vec2(90.0, 30.0)),
                );
                if quit.clicked() && !self.closing {
                    self.closing = true;
                    self.shared.set_state(ServiceState::Stopping);
                    (self.on_exit)();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            ui.add_space(4.0);
            ui.label(
                RichText::new("关闭此窗口即完全退出（不会在后台继续运行）")
                    .small()
                    .weak(),
            );
        });

        // 需要时持续重绘以反映后台状态变化
        ctx.request_repaint_after(std::time::Duration::from_millis(300));
    }
}
