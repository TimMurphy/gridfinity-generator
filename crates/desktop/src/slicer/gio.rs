//! Opens files on Linux, with the `gio` command that is part of GLib.

use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use super::{NO_SLICER, TIME_LIMIT};

pub fn open(file: &Path) -> Result<(), String> {
    // A 3MF file is also a ZIP file, so without a slicer it would open in an
    // archive manager.
    let slicer = default_app(&content_type(file)?)?;
    if slicer.is_none() || slicer == default_app("application/zip")? {
        return Err(NO_SLICER.to_owned());
    }

    // This returns once the slicer has started. The slicer shares its output, so
    // that is thrown away to keep it out of this app's terminal.
    let mut command = Command::new("gio");
    command.arg("open").arg(file).stdout(Stdio::null());
    command.stderr(Stdio::null());
    // Pressing Ctrl+C in this app's terminal must not close the slicer.
    command.process_group(0);
    let status = run(&mut command)?.status;
    if status.success() {
        Ok(())
    } else {
        Err(format!("Could not open the slicer: gio failed ({status})."))
    }
}

/// The type that the desktop gives a file, which decides the app that opens it.
fn content_type(file: &Path) -> Result<String, String> {
    let mut command = Command::new("gio");
    command.args(["info", "--attributes=standard::content-type"]);
    let output = read(command.arg(file))?;
    value_of(&output, "standard::content-type")
        .ok_or_else(|| "Could not open the slicer: the file's type is not known.".to_owned())
}

/// The desktop entry of the app that opens a type of file.
fn default_app(mime: &str) -> Result<Option<String>, String> {
    let output = read(Command::new("gio").args(["mime", mime]))?;
    Ok(value_of(&output, "Default application for"))
}

/// The end of the line that starts with `name`, after a colon and a space.
fn value_of(output: &str, name: &str) -> Option<String> {
    let mut lines = output.lines().map(str::trim);
    let line = lines.find(|line| line.starts_with(name))?;
    line.rsplit_once(": ").map(|(_, value)| value.to_owned())
}

/// What a command prints, in English.
fn read(command: &mut Command) -> Result<String, String> {
    command.env("LC_ALL", "C").stderr(Stdio::null());
    let output = run(command.stdout(Stdio::piped()))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs a command that prints little, and stops it if it takes too long.
fn run(command: &mut Command) -> Result<Output, String> {
    run_for(command, TIME_LIMIT)
}

fn run_for(command: &mut Command, limit: Duration) -> Result<Output, String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let failed = |error| format!("Could not open the slicer: could not run {name}: {error}");
    let mut child = command.stdin(Stdio::null()).spawn().map_err(failed)?;
    let start = std::time::Instant::now();
    while child.try_wait().map_err(failed)?.is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "Could not open the slicer: {name} did not respond."
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_gio_prints() {
        let mime = "Default application for ?model/3mf?: slicer.desktop\n\
                    Registered applications:\n\tslicer.desktop\n\tarchives.desktop\n";
        let app = value_of(mime, "Default application for");
        assert_eq!(app.as_deref(), Some("slicer.desktop"));
        let none = "No default applications for ?model/3mf?\n";
        assert_eq!(value_of(none, "Default application for"), None);

        let info = "uri: file:///tmp/part.3mf\nlocal path: /tmp/part.3mf\n\
                    attributes:\n  standard::content-type: model/3mf\n";
        let mime = value_of(info, "standard::content-type");
        assert_eq!(mime.as_deref(), Some("model/3mf"));
    }

    #[test]
    fn stops_a_command_that_takes_too_long() {
        let start = std::time::Instant::now();
        let limit = Duration::from_millis(50);
        assert!(run_for(Command::new("sleep").arg("20"), limit).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));

        let mut echo = Command::new("echo");
        let output = run(echo.arg("hi").stdout(Stdio::piped())).unwrap();
        assert_eq!(output.stdout, b"hi\n");
    }
}
