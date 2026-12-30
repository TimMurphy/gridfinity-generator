//! Desktop app for generating Gridfinity storage parts.

// Without this, Windows opens a terminal as well. Debug builds keep it for messages.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod bed;
mod dialog;
mod drawer;
mod fonts;
mod help;
mod history;
mod label;
mod new_version;
mod part;
mod photo_import;
mod preview;
mod project;
mod projects;
#[cfg(target_os = "macos")]
mod quit;
mod renderer;
mod save;
mod settings;
mod settings_dialog;
mod shadow;
mod slicer;
mod snapshot;
#[cfg(test)]
mod temp_dir;
mod theme;
mod value;
mod widgets;

use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use eframe::egui;
use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};

/// Why the graphics driver stopped, if it did.
static DRIVER_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn main() -> ExitCode {
    dialog::install_logger();
    // A crash also has to say something, as Windows has no terminal for it.
    let result = std::panic::catch_unwind(run);
    // Without a driver, egui may crash with a less helpful message.
    let driver_error = DRIVER_ERROR.lock().unwrap().take();
    let error = match (driver_error, result) {
        (Some(error), _) => format!("The graphics driver stopped: {error}"),
        (None, Ok(Ok(()))) => return ExitCode::SUCCESS,
        (None, Ok(Err(error))) => error.to_string(),
        (None, Err(panic)) => panic_message(&*panic),
    };
    dialog::show_failure(&error);
    ExitCode::FAILURE
}

fn run() -> eframe::Result {
    let mut app = app::App::load(settings::file());
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    // A laptop's second graphics card is not worth its battery use here.
    setup.power_preference = wgpu::PowerPreference::LowPower;
    // The window cannot be larger than this, so ask for all there is.
    let describe = setup.device_descriptor;
    setup.device_descriptor = Arc::new(move |adapter| {
        let mut device = describe(adapter);
        let largest = adapter.limits().max_texture_dimension_2d;
        device.required_limits.max_texture_dimension_2d = largest;
        device
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Gridfinity Generator")
            .with_maximized(app.opens_maximised())
            .with_inner_size(app.window_size())
            .with_min_inner_size(app::SMALLEST_WINDOW),
        wgpu_options: WgpuConfiguration {
            wgpu_setup: WgpuSetup::CreateNew(setup),
            ..Default::default()
        },
        ..Default::default()
    };
    eframe::run_native(
        "gridfinity-generator",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            if let Some(state) = &cc.wgpu_render_state {
                app.set_window(state.target_format);
                close_when_lost(&state.device, cc.egui_ctx.clone());
            }
            #[cfg(target_os = "macos")]
            quit::ask_first();
            Ok(Box::new(app))
        }),
    )
}

/// Closes the app if the graphics driver stops, as when it is updated. The window
/// would never change again, without saying why.
fn close_when_lost(device: &wgpu::Device, ctx: egui::Context) {
    device.set_device_lost_callback(move |reason, message| {
        // This is also called when the app closes.
        if reason != wgpu::DeviceLostReason::Destroyed {
            *DRIVER_ERROR.lock().unwrap() = Some(message);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx.request_repaint();
        }
    });
}

fn has_driver_stopped() -> bool {
    DRIVER_ERROR.lock().unwrap().is_some()
}

fn panic_message(panic: &(dyn std::any::Any + Send)) -> String {
    let text = panic.downcast_ref::<String>().map(String::as_str);
    text.or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown error")
        .to_owned()
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_the_message_of_a_panic() {
        let message =
            |run: fn()| super::panic_message(&*std::panic::catch_unwind(run).unwrap_err());
        assert_eq!(message(|| panic!("plain")), "plain");
        assert_eq!(message(|| panic!("number {}", 1 + 1)), "number 2");
    }
}
