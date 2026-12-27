use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use gridfinity::BinUnits;

/// A kind of file that the app can save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Stl,
    ThreeMf,
}

impl Format {
    pub const ALL: [Self; 2] = [Self::Stl, Self::ThreeMf];

    pub fn name(self) -> &'static str {
        match self {
            Self::Stl => "STL",
            Self::ThreeMf => "3MF",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::ThreeMf => "3mf",
        }
    }
}

/// Writes a hollow bin, adding the format's extension to the name if it is
/// missing. Returns the path written, or a message to show the user.
pub fn save_bin(path: &Path, units: BinUnits, format: Format) -> Result<PathBuf, String> {
    let extension = format.extension();
    let mut target = path.to_path_buf();
    if !path
        .extension()
        .is_some_and(|typed| typed.eq_ignore_ascii_case(extension))
    {
        // `set_extension` would replace the end of a name such as "bin v1.5".
        let mut name = target.into_os_string();
        name.push(format!(".{extension}"));
        target = name.into();
        // The save dialog only asked about replacing the name as typed.
        if fs::symlink_metadata(&target).is_ok() {
            return Err(format!(
                "{} already exists. To replace it, include .{extension} in the name.",
                target.display()
            ));
        }
    }

    let mesh = gridfinity::hollow_bin(units);
    let mut contents = Cursor::new(Vec::new());
    match format {
        Format::Stl => mesh.write_stl(&mut contents),
        Format::ThreeMf => mesh.write_3mf(&mut contents),
    }
    .and_then(|()| replace_file(&target, contents.get_ref()))
    .map_err(|error| format!("Could not save {}: {error}", target.display()))?;
    Ok(target)
}

/// Writes a new file next to `target`, then moves it into place, so that a
/// failure part way leaves any existing file as it was.
fn replace_file(target: &Path, contents: &[u8]) -> io::Result<()> {
    let exists = fs::symlink_metadata(target).is_ok();
    let target = if exists {
        // Replace the file that a link points to, not the link. This fails if
        // that file is missing.
        fs::canonicalize(target)?
    } else {
        target.to_path_buf()
    };
    if exists {
        // Moving a file into place would ignore that the old one is read-only.
        OpenOptions::new().write(true).open(&target)?;
    }

    let mut name = OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = target.with_file_name(name);

    let mut file = File::create_new(&temporary)?;
    if let Ok(existing) = fs::metadata(&target) {
        // Some drives do not allow this, which is no reason to fail.
        let _ = file.set_permissions(existing.permissions());
    }
    let result = file
        .write_all(contents)
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temporary, &target));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const UNITS: BinUnits = BinUnits {
        length: 2,
        width: 1,
        height: 4,
    };

    /// An empty folder that is deleted at the end of the test.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let id = std::process::id();
            let path = std::env::temp_dir().join(format!("gridfinity-{name}-{id}"));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn saves_the_chosen_bin() {
        let dir = TempDir::new("saves");
        let path = dir.0.join("bin.stl");
        assert_eq!(save_bin(&path, UNITS, Format::Stl), Ok(path.clone()));

        let mut expected = Vec::new();
        gridfinity::hollow_bin(UNITS)
            .write_stl(&mut expected)
            .unwrap();
        assert_eq!(fs::read(path).unwrap(), expected);
    }

    #[test]
    fn adds_a_missing_extension_without_replacing_a_file() {
        let dir = TempDir::new("extension");
        let typed = dir.0.join("bin");
        let saved = dir.0.join("bin.stl");
        assert_eq!(save_bin(&typed, UNITS, Format::Stl), Ok(saved.clone()));

        let before = fs::read(&saved).unwrap();
        assert!(
            save_bin(&typed, BinUnits::MIN, Format::Stl)
                .unwrap_err()
                .contains("already exists")
        );
        assert_eq!(fs::read(&saved).unwrap(), before);
    }

    #[test]
    fn saves_3mf_with_its_own_extension() {
        let dir = TempDir::new("3mf");
        assert_eq!(
            save_bin(&dir.0.join("bin.stl"), UNITS, Format::ThreeMf),
            Ok(dir.0.join("bin.stl.3mf"))
        );
        let path = dir.0.join("bin.3mf");
        assert_eq!(save_bin(&path, UNITS, Format::ThreeMf), Ok(path.clone()));
        // ZIP archives start like this.
        assert!(fs::read(path).unwrap().starts_with(b"PK\x03\x04"));
    }

    #[test]
    fn keeps_dots_in_the_name() {
        let dir = TempDir::new("dots");
        assert_eq!(
            save_bin(&dir.0.join("bin v1.5"), UNITS, Format::Stl),
            Ok(dir.0.join("bin v1.5.stl"))
        );
        assert_eq!(
            save_bin(&dir.0.join("BIN.STL"), UNITS, Format::Stl),
            Ok(dir.0.join("BIN.STL"))
        );
    }

    #[test]
    fn replaces_a_file_and_leaves_nothing_else_behind() {
        let dir = TempDir::new("replaces");
        let path = dir.0.join("bin.stl");
        fs::write(&path, "old").unwrap();
        save_bin(&path, UNITS, Format::Stl).unwrap();
        assert!(fs::metadata(&path).unwrap().len() > 3);
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn does_not_replace_a_read_only_file() {
        let dir = TempDir::new("read-only");
        let path = dir.0.join("bin.stl");
        fs::write(&path, "old").unwrap();
        let mut permissions = fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(true);
        fs::set_permissions(&path, permissions).unwrap();

        // The superuser can write to read-only files.
        if OpenOptions::new().write(true).open(&path).is_err() {
            assert!(save_bin(&path, UNITS, Format::Stl).is_err());
            assert_eq!(fs::read(&path).unwrap(), b"old");
        }
    }

    #[cfg(unix)]
    #[test]
    fn saves_through_links_without_replacing_them() {
        let dir = TempDir::new("links");
        let (file, link) = (dir.0.join("file.stl"), dir.0.join("link.stl"));
        std::os::unix::fs::symlink(&file, &link).unwrap();

        // The linked file is missing, so there is nowhere to save.
        assert!(save_bin(&link, UNITS, Format::Stl).is_err());
        assert!(save_bin(&dir.0.join("link"), UNITS, Format::Stl).is_err());

        fs::write(&file, "old").unwrap();
        save_bin(&link, UNITS, Format::Stl).unwrap();
        assert!(fs::metadata(&file).unwrap().len() > 3);
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[test]
    fn a_failed_replacement_cleans_up() {
        let dir = TempDir::new("cleanup");
        // A folder in the way makes the save fail.
        let path = dir.0.join("bin.stl");
        fs::create_dir(&path).unwrap();
        assert!(save_bin(&path, UNITS, Format::Stl).is_err());
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }

    #[test]
    fn reports_a_failed_save() {
        let dir = TempDir::new("fails");
        let error = save_bin(&dir.0.join("missing/bin.stl"), UNITS, Format::Stl).unwrap_err();
        assert!(error.starts_with("Could not save"), "{error}");
    }
}
