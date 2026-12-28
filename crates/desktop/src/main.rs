//! Desktop app for generating Gridfinity storage parts.

// Without this, Windows opens a terminal as well. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod dialog;
mod fonts;
mod help;
mod label;
mod part;
mod photo_import;
mod preview;
mod renderer;
mod save;
mod settings;
mod settings_dialog;
mod shadow;
mod slicer;
#[cfg(test)]
mod temp_dir;
mod theme;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    dialog::install_logger();
    let app = app::App::load(settings::file());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gridfinity Generator")
            .with_maximized(app.opens_maximised())
            .with_inner_size(app.window_size())
            .with_min_inner_size(app::SMALLEST_WINDOW),
        ..Default::default()
    };
    eframe::run_native(
        "gridfinity-generator",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
