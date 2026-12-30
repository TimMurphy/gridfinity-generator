//! Opens parts in the app that the desktop has registered for 3MF files.

use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::part::{Colours, Part};
use crate::save::{Format, save_part};

#[cfg_attr(windows, path = "slicer/windows.rs")]
#[cfg_attr(target_os = "macos", path = "slicer/macos.rs")]
#[cfg_attr(not(any(windows, target_os = "macos")), path = "slicer/gio.rs")]
mod system;

const NO_SLICER: &str = "No slicer is registered for 3MF files. Set yours as the default app \
                         for them, or save the part and open it there.";

/// How long to keep files that were sent, as a slicer may read one again.
const KEEP: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// How long to wait for the system each time. It normally takes a moment, but
/// closing the app waits for it.
const TIME_LIMIT: Duration = Duration::from_secs(5);

/// Writes a part to the app's cache folder and opens it in the registered
/// slicer. Returns a message to show the user if that fails.
pub fn send(part: &Part, colours: Colours) -> Result<(), String> {
    // Not the system's temporary folder, which Flatpak apps cannot see.
    let folder = cache_folder().ok_or("Could not find a folder for the slicer's file.")?;
    let folder = folder.join("gridfinity-generator").join("sent");
    let file = write_part(&folder, part, colours, SystemTime::now())?;

    system::open(&file)
}

/// Opens a file on another thread, and stops waiting after a while. The system may
/// still be starting a large slicer or asking the user something then, so that is
/// not a failure.
#[cfg(any(windows, target_os = "macos", test))]
fn open_within(
    limit: Duration,
    open: impl FnOnce() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(open()));
    receiver.recv_timeout(limit).unwrap_or(Ok(()))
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
    let from = |name| {
        let path = std::env::var_os(name).map(PathBuf::from);
        path.filter(|path| path.is_absolute())
    };
    let in_home = |folder| Some(std::env::home_dir()?.join(folder));
    if cfg!(windows) {
        from("LOCALAPPDATA").or_else(|| in_home("AppData/Local"))
    } else if cfg!(target_os = "macos") {
        in_home("Library/Caches")
    } else {
        from("XDG_CACHE_HOME").or_else(|| in_home(".cache"))
    }
}

#[cfg(test)]
mod tests {
    use gridfinity::{BaseplateOptions, BaseplateUnits, Edging};

    use super::*;
    use crate::temp_dir::TempDir;

    const PLATE: Part = Part::Baseplate(
        BaseplateOptions {
            units: BaseplateUnits {
                length: 2,
                width: 1,
            },
            edging: Edging::NONE,
            magnet: None,
            screw: None,
        },
        None,
    );

    /// Needs an app for 3MF files that copies them to `TEST_SLICER_OUTPUT`, which the
    /// release workflow sets up.
    #[test]
    #[ignore = "opens an app"]
    fn sends_to_the_registered_app() {
        let copy = PathBuf::from(std::env::var_os("TEST_SLICER_OUTPUT").unwrap());
        send(&PLATE, Colours::default()).unwrap();
        for _ in 0..300 {
            if fs::read(&copy).is_ok_and(|file| file.starts_with(b"PK\x03\x04")) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("the app did not get the file");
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

    #[test]
    fn does_not_wait_for_a_slow_slicer() {
        let limit = Duration::from_secs(20);
        let failed = || Err("failed".to_owned());
        assert_eq!(open_within(limit, failed), failed());

        let slow = move || {
            std::thread::sleep(limit);
            failed()
        };
        assert_eq!(open_within(Duration::from_millis(50), slow), Ok(()));
    }
}
