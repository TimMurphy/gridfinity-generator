//! Desktop app for generating Gridfinity storage parts.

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
mod shadow;
mod slicer;
#[cfg(test)]
mod temp_dir;
mod theme;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    dialog::install_logger();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gridfinity Generator")
            .with_maximized(true)
            .with_inner_size([800.0, 600.0])
            .with_min_inner_size(app::SMALLEST_WINDOW),
        ..Default::default()
    };
    eframe::run_native(
        "gridfinity-generator",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::<app::App>::default())
        }),
    )
}
