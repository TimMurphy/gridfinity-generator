use std::path::{Path, PathBuf};
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::project::EXTENSION;

/// The error logged by the last kind of dialog that the dialog library tried.
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// Asks where to save a file, starting with this name, in the same folder if it has one.
/// `kind` is what the user calls these files. Returns `None` if the user cancelled, or a
/// message to show the user if the dialog could not be opened.
///
/// Only one dialog may be open at a time.
pub fn ask_where_to_save(
    last: &Path,
    kind: &str,
    extension: &str,
) -> Result<Option<PathBuf>, String> {
    let file_name = last.file_name().unwrap_or_default().to_string_lossy();
    // Tests must not open a real dialog, as nobody would close it.
    if cfg!(test) {
        return Err(format!("No dialog in tests for {file_name}"));
    }
    take_error();
    let mut dialog = rfd::FileDialog::new()
        .set_title(format!("Save {kind}"))
        .add_filter(kind, &[extension])
        .set_file_name(file_name);
    if let Some(folder) = last.parent().filter(|folder| folder.is_dir()) {
        dialog = dialog.set_directory(folder);
    }
    match (dialog.save_file(), take_error()) {
        (None, Some(error)) => Err(format!("Could not open the save dialog: {error}")),
        (path, _) => Ok(path),
    }
}

/// Asks for a photo to open, in the same way as [`ask_where_to_save`].
pub fn ask_for_photo() -> Result<Option<PathBuf>, String> {
    let extensions = ["jpg", "jpeg", "png", "webp", "JPG", "JPEG", "PNG", "WEBP"];
    ask_what_to_open("Open photo", "Photos", &extensions)
}

/// Asks for a project to open, in the same way.
pub fn ask_for_project() -> Result<Option<PathBuf>, String> {
    if cfg!(test) {
        return Err("No dialog in tests for a project".to_owned());
    }
    ask_what_to_open("Open project", "Projects", &[EXTENSION])
}

fn ask_what_to_open(
    title: &str,
    kind: &str,
    extensions: &[&str],
) -> Result<Option<PathBuf>, String> {
    take_error();
    let path = rfd::FileDialog::new()
        .set_title(title)
        .add_filter(kind, extensions)
        .pick_file();
    match (path, take_error()) {
        (None, Some(error)) => Err(format!("Could not open the file dialog: {error}")),
        (path, _) => Ok(path),
    }
}

/// Tells the user why the app could not start or had to stop.
pub fn show_failure(error: &str) {
    eprintln!("Gridfinity Generator stopped: {error}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        // The release workflow tells this from the app's window by its title.
        .set_title("Gridfinity Generator error")
        .set_description(format!("Gridfinity Generator had to stop.\n\n{error}"))
        .show();
}

/// Prints warnings and errors, and notices when a dialog fails. `rfd` returns
/// the same value for that as for cancelling, so its log is the only clue. It
/// logs nothing if the desktop accepts the request but then shows no dialog, so
/// that still looks like cancelling.
pub fn install_logger() {
    if log::set_logger(&Logger).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

struct Logger;

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= Level::Warn
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        eprintln!("{}: {}", record.level(), record.args());
        if record.target().starts_with("rfd") {
            // A warning means it is trying another kind of dialog, so an earlier
            // error no longer matters.
            let error = (record.level() == Level::Error).then(|| record.args().to_string());
            *LAST_ERROR.lock().unwrap() = error;
        }
    }

    fn flush(&self) {}
}

fn take_error() -> Option<String> {
    LAST_ERROR.lock().unwrap().take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notices_only_dialog_errors() {
        install_logger();
        log::error!(target: "winit", "unrelated");
        log::warn!(target: "rfd::backend", "using a fallback");
        assert_eq!(take_error(), None);

        log::error!(target: "rfd::backend", "no dialog");
        assert_eq!(take_error().as_deref(), Some("no dialog"));
        assert_eq!(take_error(), None);

        log::error!(target: "rfd::backend", "first kind failed");
        log::warn!(target: "rfd::backend", "using a fallback");
        assert_eq!(take_error(), None);
    }
}
