fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default().with_inner_size([360.0, 240.0]),
        ..Default::default()
    };
    eframe::run_simple_native("Linker PoC", opts, move |ctx, _f| {
        eframe::egui::CentralPanel::default().show(ctx, |ui| {
            ui.label("服务正在运行 127.0.0.1:12345");
            if ui.button("退出").clicked() { ctx.send_viewport_cmd(eframe::egui::ViewportCommand::Close); }
        });
    })
}
