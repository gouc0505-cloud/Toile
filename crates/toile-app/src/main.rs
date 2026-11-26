//! Toile desktop studio.
// a release build on Windows opens just the app window, no console window behind it
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod catwalk_ui;
mod construct_ui;
mod icons;
mod panels;
mod refimg_ui;
mod stage_ui;
mod style;
mod sheets_ui;
mod table_ui;
mod wardrobe;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Toile")
            .with_inner_size([1480.0, 920.0])
            .with_min_inner_size([980.0, 640.0])
            .with_drag_and_drop(true)
            .with_icon(eframe::egui::IconData { rgba: include_bytes!("../assets/icon_128.rgba").to_vec(), width: 128, height: 128 }),
        ..Default::default()
    };
    eframe::run_native("Toile", options, Box::new(|cc| Ok(Box::new(app::ToileApp::new(cc)))))
}
