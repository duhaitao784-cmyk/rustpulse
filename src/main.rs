#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod app;
mod desktop;
mod model;
mod monitor;
mod settings;
mod ui;

const ICON: &[u8] = include_bytes!("../assets/icons/rustpulse.png");
const INITIAL_SIZE: egui::Vec2 = egui::vec2(1200.0, 800.0);
const MIN_SIZE: egui::Vec2 = egui::vec2(520.0, 360.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let icon = eframe::icon_data::from_png_bytes(ICON)?;
    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(INITIAL_SIZE)
            .with_min_inner_size(MIN_SIZE)
            .with_icon(icon.clone()),
        ..Default::default()
    };

    eframe::run_native(
        "RustPulse",
        options,
        Box::new(move |cc| Ok(Box::new(app::RustPulse::new(cc, icon)))),
    )?;
    Ok(())
}
