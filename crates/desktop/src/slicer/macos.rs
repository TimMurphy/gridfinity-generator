//! Opens files on macOS, with its `open` command.

use std::path::Path;
use std::process::{Command, Stdio};

use super::{NO_SLICER, TIME_LIMIT, open_within};

pub fn open(file: &Path) -> Result<(), String> {
    let mut command = Command::new("/usr/bin/open");
    command.arg(file).stdin(Stdio::null());
    open_within(TIME_LIMIT, || run(command))
}

fn run(mut command: Command) -> Result<(), String> {
    // The slicer does not share this command's output, as macOS starts it.
    let output = command
        .output()
        .map_err(|error| format!("Could not open the slicer: could not run open: {error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    if error.contains("No application knows how to open") {
        return Err(NO_SLICER.to_owned());
    }
    Err(format!("Could not open the slicer: {}", error.trim()))
}
