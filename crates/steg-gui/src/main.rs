//! StegLab 桌面端入口。

mod app;
mod assets;
mod audio_player;
mod theme;
mod views;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1100.0, 650.0])
            .with_min_inner_size([960.0, 620.0])
            .with_title("StegLab · 隐写工具箱"),
        ..Default::default()
    };
    eframe::run_native(
        "StegLab",
        options,
        Box::new(|cc| {
            theme::setup(&cc.egui_ctx);
            Ok(Box::new(app::StegApp::new()))
        }),
    )
}
