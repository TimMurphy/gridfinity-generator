//! Opens parts in the app that the desktop has registered for 3MF files.

use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::part::{Colours, Part};
use crate::save::{Format, save_part};

/// How long to keep files that were sent, as a slicer may read one again.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How long to wait for each `gio` command. They normally take a moment, but
/// closing the app waits for them.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Writes a part to the app's cache folder and opens it in the registered
/// slicer. Returns a message to show the user if that fails.
pub fn send(part: &Part, colours: Colours) -> Result<(), String> {
    // Not the system's temporary folder, which Flatpak apps cannot see.
    let folder = cache_folder().ok_or("Could not find a folder for the slicer's file.")?;
    let folder = folder.join("gridfinity-generator").join("sent");
    let file = write_part(&folder, part, colours, SystemTime::now())?;

    // A 3MF file is also a ZIP file, so without a slicer it would open in an
    // archive manager.
    let slicer = default_app(&content_type(&file)?)?;
    if slicer.is_none() || slicer == default_app("application/zip")? {
        return Err(
            "No slicer is registered for 3MF files. Set yours as the default app \
             for them, or save the part and open it there."
                .to_owned(),
        );
    }

    // This returns once the slicer has started. The slicer shares its output, so
    // that is thrown away to keep it out of this app's terminal.
    let mut command = Command::new("gio");
    command.arg("open").arg(file).stdout(Stdio::null());
    // Pressing Ctrl+C in this app's terminal must not close the slicer.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let status = run(&mut command, TIME_LIMIT)?.status;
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
    command.env("LC_ALL", "C").stdout(Stdio::piped());
    let output = run(command, TIME_LIMIT)?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs a command that prints little, and stops it if it takes too long.
fn run(command: &mut Command, limit: Duration) -> Result<Output, String> {
    let failed = |error| format!("Could not open the slicer: could not run gio: {error}");
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(failed)?;
    let start = Instant::now();
    while child.try_wait().map_err(failed)?.is_none() {
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Could not open the slicer: gio did not respond.".to_owned());
        }
        thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().map_err(failed)
}

/// Writes a part as 3MF in a new folder inside `sent`, so that it never replaces
/// a file that the user has since changed in the slicer. Deletes old files.
fn write_part(
    sent: &Path,
    part: &Part,
    colours: Colours,
    now: SystemTime,
) -> Result<PathBuf, String> {
    delete_old(sent, now);

    let failed = |error| format!("Could not create a folder in {}: {error}", sent.display());
    fs::create_dir_all(sent).map_err(failed)?;
    // The folder's name is the time in milliseconds, or the next one not in use.
    let since_epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let mut stamp = since_epoch.as_secs() * 1000 + u64::from(since_epoch.subsec_millis());
    let folder = loop {
        let folder = sent.join(stamp.to_string());
        match fs::create_dir(&folder) {
            Ok(()) => break folder,
            Err(error) if error.kind() == ErrorKind::AlreadyExists => stamp += 1,
            Err(error) => return Err(failed(error)),
        }
    };

    let format = Format::ThreeMf;
    let name = format!("{}.{}", part.file_stem(), format.extension());
    let file = save_part(&folder.join(name), part, colours, format)?;
    // Giving the file the same time shows later whether it has been changed. If
    // this fails, the file is kept for good.
    let _ = File::options()
        .write(true)
        .open(&file)
        .and_then(|file| file.set_modified(time_of(stamp)));
    Ok(file)
}

/// Deletes files that were sent long ago, unless they have been changed since.
/// They only take up space, so failing does not matter.
fn delete_old(sent: &Path, now: SystemTime) {
    for folder in fs::read_dir(sent).into_iter().flatten().flatten() {
        let name = folder.file_name();
        let Some(time) = name.to_str().and_then(|n| n.parse().ok()).map(time_of) else {
            continue;
        };
        if now.duration_since(time).is_ok_and(|age| age > KEEP) {
            for file in fs::read_dir(folder.path()).into_iter().flatten().flatten() {
                let modified = file.metadata().and_then(|data| data.modified());
                if modified.is_ok_and(|modified| modified == time) {
                    let _ = fs::remove_file(file.path());
                }
            }
            // This leaves folders that are not empty.
            let _ = fs::remove_dir(folder.path());
        }
    }
}

fn time_of(stamp: u64) -> SystemTime {
    // A number that is too large for a time is not one of our folders.
    UNIX_EPOCH
        .checked_add(Duration::from_millis(stamp))
        .unwrap_or(UNIX_EPOCH)
}

/// The folder for files that apps can create again.
fn cache_folder() -> Option<PathBuf> {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".cache")))
}

#[cfg(test)]
mod tests {
    use gridfinity::{BaseplateOptions, BaseplateUnits};

    use super::*;
    use crate::temp_dir::TempDir;

    const PLATE: Part = Part::Baseplate(BaseplateOptions {
        units: BaseplateUnits {
            length: 2,
            width: 1,
        },
        magnet: None,
        screw: None,
    });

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
    fn sending_again_keeps_the_earlier_file() {
        let dir = TempDir::new("sent-again");
        let now = SystemTime::now();
        let first = write_part(&dir.0, &PLATE, Colours::default(), now).unwrap();
        assert!(first.ends_with("baseplate-2x1.3mf"));
        assert!(fs::read(&first).unwrap().starts_with(b"PK\x03\x04"));

        fs::write(&first, "changed").unwrap();
        let second = write_part(&dir.0, &PLATE, Colours::default(), now).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(first).unwrap(), b"changed");
    }

    #[test]
    fn deletes_only_old_files_that_have_not_changed() {
        let dir = TempDir::new("sent-old");
        let now = SystemTime::now();
        let sent = |days: u64| {
            let time = now - Duration::from_secs(days * 24 * 60 * 60);
            write_part(&dir.0, &PLATE, Colours::default(), time).unwrap()
        };
        let [old, changed, recent] = [9, 8, 6].map(sent);
        fs::write(&changed, "changed").unwrap();
        fs::write(dir.0.join("other"), "not ours").unwrap();

        delete_old(&dir.0, now);
        assert!(!old.parent().unwrap().exists());
        assert!(changed.exists());
        assert!(recent.exists());
        assert!(dir.0.join("other").exists());
    }

    #[cfg(unix)]
    #[test]
    fn stops_a_command_that_takes_too_long() {
        let start = Instant::now();
        let limit = Duration::from_millis(50);
        assert!(run(Command::new("sleep").arg("20"), limit).is_err());
        assert!(start.elapsed() < Duration::from_secs(10));

        let mut echo = Command::new("echo");
        let output = run(echo.arg("hi").stdout(Stdio::piped()), TIME_LIMIT).unwrap();
        assert_eq!(output.stdout, b"hi\n");
    }
}
