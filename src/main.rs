#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod actions;
mod app;
mod desktop;
mod model;
mod monitor;
mod settings;
mod ui;
#[cfg(windows)]
mod update;

const ICON: &[u8] = include_bytes!("../assets/icons/rustpulse.png");
const INITIAL_SIZE: egui::Vec2 = egui::vec2(1200.0, 800.0);
const MIN_SIZE: egui::Vec2 = egui::vec2(520.0, 360.0);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(windows)]
    update::finish_restart();
    let icon = eframe::icon_data::from_png_bytes(ICON)?;
    let options = eframe::NativeOptions {
        centered: true,
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(INITIAL_SIZE)
            .with_min_inner_size(MIN_SIZE)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        "RustPulse",
        options,
        Box::new(|cc| Ok(Box::new(app::RustPulse::new(cc)))),
    )?;
    Ok(())
}
