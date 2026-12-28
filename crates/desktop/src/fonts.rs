//! Lists the fonts installed on the system.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use eframe::egui;
use fontdb::{Database, FaceInfo, Family, Query, Source, Style};
use gridfinity::Font;

use crate::preview::RepaintOnDrop;

/// The regular, bold and italic versions of a font, under one name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontFamily {
    pub name: String,
    faces: Vec<Face>,
}

/// One font in a file.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Face {
    /// The file, and which font in it, or `None` for the one built into the app.
    file: Option<(PathBuf, u32)>,
    /// 400 is regular and 700 is bold.
    weight: u16,
    italic: bool,
    /// How far from the normal width it is.
    stretch: u16,
}

impl Face {
    const BUILT_IN: Self = Self {
        file: None,
        weight: 400,
        italic: false,
        stretch: 0,
    };

    fn is_bold(&self) -> bool {
        self.weight >= 600
    }

    fn load(&self) -> Option<Font> {
        match &self.file {
            Some((path, index)) => Font::new(std::fs::read(path).ok()?, *index),
            None => {
                let fonts = egui::FontDefinitions::default().font_data;
                let data = fonts.get("Ubuntu-Light")?;
                Font::new((*data.font).as_ref().to_vec(), data.index)
            }
        }
    }
}

impl FontFamily {
    /// The nearest face to what is wanted. Letters can be slanted if there are no
    /// italics, but only some fonts can be made bold.
    fn face(&self, bold: bool, italic: bool) -> Option<&Face> {
        let weight = if bold { 700 } else { 400 };
        self.faces.iter().min_by_key(|face| {
            // The right width matters most, and italics cannot be undone.
            (
                face.stretch,
                face.italic && !italic,
                face.is_bold() != bold,
                face.italic != italic,
                face.weight.abs_diff(weight),
            )
        })
    }

    /// Reads the font. Fonts without italics are slanted instead. Returns a
    /// message to show the user if it cannot be read or has no bold.
    pub fn load(&self, bold: bool, italic: bool) -> Result<Font, String> {
        let face = self.face(bold, italic);
        let mut font = face
            .and_then(Face::load)
            .ok_or_else(|| format!("Could not read the font {}.", self.name))?;
        if bold {
            // Variable fonts start out regular, whatever weight they list.
            font = match font.bold() {
                Some(bold) => bold,
                None if face.is_some_and(Face::is_bold) => font,
                None => return Err(format!("{} has no bold letters.", self.name)),
            };
        }
        if italic && !face.is_some_and(|face| face.italic) {
            font = font.slanted();
        }
        Ok(font)
    }
}

/// Every font to choose from, in order of name. There is always at least one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontList {
    pub families: Vec<FontFamily>,
    /// The system's sans-serif font.
    pub default: usize,
}

impl FontList {
    fn installed() -> Self {
        let mut database = Database::new();
        database.load_system_fonts();
        let is_listed = |wanted: &(PathBuf, u32)| {
            database
                .faces()
                .any(|f| file_of(f).as_ref() == Some(wanted))
        };
        let default = system_sans_serif().filter(is_listed).or_else(|| {
            let query = Query {
                families: &[Family::SansSerif],
                ..Query::default()
            };
            file_of(database.face(database.query(&query)?)?)
        });
        let faces = database.faces().filter_map(|info| {
            let face = Face {
                file: Some(file_of(info)?),
                weight: info.weight.0,
                italic: info.style != Style::Normal,
                stretch: info.stretch.to_number().abs_diff(5),
            };
            Some((info.families.first()?.0.clone(), face))
        });
        Self::new(faces.collect(), default)
    }

    fn new(faces: Vec<(String, Face)>, default: Option<(PathBuf, u32)>) -> Self {
        let mut by_name: BTreeMap<_, FontFamily> = BTreeMap::new();
        for (name, face) in faces {
            // In order of name, whether or not it starts with a capital.
            let family = by_name
                .entry((name.to_lowercase(), name.clone()))
                .or_insert_with(|| FontFamily {
                    name,
                    faces: Vec::new(),
                });
            family.faces.push(face);
        }
        let families: Vec<_> = by_name.into_values().collect();
        if families.is_empty() {
            return Self::built_in();
        }
        let is_default = |family: &FontFamily| family.faces.iter().any(|f| f.file == default);
        let default = families.iter().position(is_default).unwrap_or_default();
        Self { families, default }
    }

    /// The place of a family in the list.
    pub fn find(&self, name: &str) -> Option<usize> {
        self.families.iter().position(|family| family.name == name)
    }

    /// Only the font that is part of the app.
    pub fn built_in() -> Self {
        Self {
            families: vec![FontFamily {
                name: "Ubuntu Light".to_owned(),
                faces: vec![Face::BUILT_IN],
            }],
            default: 0,
        }
    }
}

/// The font that the desktop uses for "sans-serif". It is worked out from many
/// settings, so ask rather than repeat that here.
fn system_sans_serif() -> Option<(PathBuf, u32)> {
    let output = Command::new("fc-match")
        .args(["--format=%{file}\n%{index}", "sans-serif"])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    parse_match(&String::from_utf8(output.stdout).ok()?)
}

/// Reads a path, then an index on the next line.
fn parse_match(output: &str) -> Option<(PathBuf, u32)> {
    let (path, index) = output.split_once('\n')?;
    let index: u32 = index.trim().parse().ok()?;
    // The upper half picks a named style of a variable font.
    Some((PathBuf::from(path), index & 0xFFFF))
}

fn file_of(face: &FaceInfo) -> Option<(PathBuf, u32)> {
    match &face.source {
        Source::File(path) => Some((path.clone(), face.index)),
        _ => None,
    }
}

/// The list, which is read on another thread when first needed.
#[derive(Default)]
pub enum Fonts {
    #[default]
    NotRead,
    Reading(Receiver<FontList>),
    Ready(FontList),
}

impl Fonts {
    /// Returns the list once it has been read.
    pub fn get(&mut self, ctx: &egui::Context) -> Option<&FontList> {
        match self {
            Self::NotRead => {
                let (sender, receiver) = channel();
                let ctx = ctx.clone();
                thread::spawn(move || {
                    let _repaint = RepaintOnDrop(ctx);
                    let sender = sender;
                    // Sending only fails if the app has closed.
                    let _ = sender.send(FontList::installed());
                });
                *self = Self::Reading(receiver);
            }
            Self::Reading(receiver) => match receiver.try_recv() {
                Ok(list) => *self = Self::Ready(list),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => {
                    *self = Self::Ready(FontList::built_in());
                }
            },
            Self::Ready(_) => {}
        }
        match self {
            Self::Ready(list) => Some(list),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(file: &str, weight: u16, italic: bool) -> Face {
        Face {
            file: Some((PathBuf::from(file), 0)),
            weight,
            italic,
            stretch: 0,
        }
    }

    #[test]
    fn groups_fonts_by_name_with_the_default_selected() {
        let faces = vec![
            ("Sans".to_owned(), face("/bold", 700, false)),
            ("arial".to_owned(), face("/arial", 400, false)),
            ("Sans".to_owned(), face("/sans", 400, false)),
            ("Zed".to_owned(), face("/zed", 400, false)),
        ];
        let list = FontList::new(faces, Some((PathBuf::from("/sans"), 0)));
        let names: Vec<_> = list.families.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["arial", "Sans", "Zed"]);
        assert_eq!(list.default, 1);
        assert_eq!(list.families[1].faces.len(), 2);
    }

    #[test]
    fn finds_the_font_of_a_named_style() {
        let expected = Some((PathBuf::from("/a.ttf"), 2));
        assert_eq!(parse_match("/a.ttf\n2"), expected);
        assert_eq!(parse_match("/a.ttf\n589826"), expected);
        assert_eq!(parse_match("/a.ttf"), None);
    }

    #[test]
    fn picks_the_nearest_face() {
        let family = |faces: &[(&str, u16, bool)]| FontFamily {
            name: "Test".to_owned(),
            faces: faces.iter().map(|&(f, w, i)| face(f, w, i)).collect(),
        };
        let pick = |family: &FontFamily, bold, italic| {
            let file = family.face(bold, italic).unwrap().file.clone();
            file.unwrap().0.display().to_string()
        };
        let no_bold_italic = family(&[("r", 400, false), ("i", 400, true), ("b", 700, false)]);
        assert_eq!(pick(&no_bold_italic, false, false), "r");
        assert_eq!(pick(&no_bold_italic, false, true), "i");
        assert_eq!(pick(&no_bold_italic, true, false), "b");
        // The bold can be slanted, but the italic cannot be made bold.
        assert_eq!(pick(&no_bold_italic, true, true), "b");
        let variable = family(&[("r", 400, false), ("i", 400, true)]);
        assert_eq!(pick(&variable, true, true), "i");
        let no_bold = family(&[("r", 400, false), ("bi", 700, true)]);
        assert_eq!(pick(&no_bold, true, false), "r");
        assert_eq!(pick(&no_bold, true, true), "bi");
        assert_eq!(pick(&no_bold, false, true), "r");
    }

    #[test]
    fn there_is_always_a_font_that_works() {
        let list = FontList::new(Vec::new(), None);
        assert_eq!(list, FontList::built_in());
        let family = &list.families[list.default];
        assert!(family.load(false, false).is_ok());
        assert!(family.load(false, true).is_ok());
        // The built-in font only comes in one weight.
        assert!(family.load(true, false).unwrap_err().contains("no bold"));

        let missing = FontFamily {
            name: "Missing".to_owned(),
            faces: vec![face("/missing/font.ttf", 400, false)],
        };
        assert!(missing.load(false, false).is_err());
    }

    #[test]
    fn reads_the_installed_fonts() {
        let list = FontList::installed();
        let default = &list.families[list.default];
        assert!(default.load(false, false).is_ok());
    }
}
