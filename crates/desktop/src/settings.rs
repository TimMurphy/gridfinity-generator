//! The values that the app starts with, and the file that keeps them.

use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};

use gridfinity::{
    Bed, BinUnits, Drawer, LengthEdging, Magnet, NARROWEST_FINGER_SCOOP, Paper, SHALLOWEST_POCKET,
    SHALLOWEST_TEXT, SMALLEST_SCOOP, Screw, Side, TabPosition, TextStyle, WidthEdging,
    deepest_pocket, deepest_text, largest_scoop,
};

use crate::app::{Kind, MAX_UNITS};
use crate::bed::BEDS;
use crate::drawer::{DRAWERS, SPACES};
use crate::label::{LONGEST_TEXT, LabelChoices, TEXT_SIZES};
use crate::new_version::VersionCheck;
use crate::part::{Colours, colour_code, read_colour};
use crate::photo_import::{PhotoSettings, SENSITIVITIES};
use crate::save::replace_file;
use crate::shadow::{CLEARANCES, NewItems, WIDEST_SCOOP};

/// How far the preview can be turned and tilted at the start, in degrees.
pub const VIEW_TURNS: RangeInclusive<f64> = -180.0..=180.0;
pub const VIEW_TILTS: RangeInclusive<f64> = -90.0..=90.0;
/// The sizes of a window that is not maximised, in points.
pub const WINDOW_WIDTHS: RangeInclusive<u32> = 480..=10_000;
pub const WINDOW_HEIGHTS: RangeInclusive<u32> = 400..=10_000;
/// Space between new items and past a new finger scoop, in millimetres.
pub const GAPS: RangeInclusive<f64> = 0.0..=50.0;
/// Grams in a cubic centimetre of filament, from foamed plastic to plastic with metal.
pub const DENSITIES: RangeInclusive<f64> = 0.3..=10.0;
/// How much of the inside of a part the slicer fills, as a percentage.
pub const INFILLS: RangeInclusive<u32> = 0..=100;

/// What everything starts as. To add a value, add it to [`Settings::each`] and to the
/// dialog as well.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    pub kind: Kind,
    pub units: BinUnits,
    pub colours: Colours,
    /// Grams in a cubic centimetre of filament.
    pub density: f64,
    /// Percentage of the inside that the slicer fills.
    pub infill: u32,
    pub maximised: bool,
    /// Width and height of a window that is not maximised.
    pub window: [u32; 2],
    /// Turn and tilt of the preview, in degrees.
    pub view: [f64; 2],
    pub stacking_lip: bool,
    pub label_tab: bool,
    pub scoop: bool,
    pub scoop_radius: f64,
    pub magnet_holes: bool,
    pub magnet: Magnet,
    pub fit_drawer: bool,
    pub drawer: Drawer,
    pub screw_holes: bool,
    pub screw: Screw,
    pub split: bool,
    /// Of the printer, so this has no control in the window.
    pub bed: Bed,
    pub label: LabelChoices,
    pub shadow_lip: bool,
    pub clearance: f64,
    pub new_items: NewItems,
    pub photo: PhotoSettings,
    /// Not something to start with, but the user's answer to a question.
    pub version_check: VersionCheck,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kind: Kind::Bin,
            units: BinUnits {
                length: 1,
                width: 1,
                height: 3,
            },
            colours: Colours::default(),
            // PLA.
            density: 1.24,
            infill: 15,
            maximised: true,
            window: [800, 600],
            view: [34.0, 43.0],
            stacking_lip: true,
            label_tab: false,
            scoop: false,
            scoop_radius: 10.0,
            magnet_holes: false,
            magnet: Magnet::STANDARD,
            fit_drawer: false,
            drawer: Drawer {
                length: 200.0,
                width: 150.0,
                space: 1.0,
                length_edging: LengthEdging::Both,
                width_edging: WidthEdging::Both,
            },
            screw_holes: false,
            screw: Screw::STANDARD,
            split: false,
            bed: Bed {
                length: 220.0,
                width: 220.0,
            },
            label: LabelChoices::default(),
            shadow_lip: false,
            clearance: 0.5,
            new_items: NewItems::default(),
            photo: PhotoSettings::default(),
            version_check: VersionCheck::Ask,
        }
    }
}

/// One value, for reading and writing it as text.
enum Value<'a> {
    Switch(&'a mut bool),
    Whole(&'a mut u32, RangeInclusive<u32>),
    Number(&'a mut f64, RangeInclusive<f64>),
    Colour(&'a mut [u8; 3]),
    /// One line, with the most characters.
    Text(&'a mut String, usize),
    Name(&'a mut dyn Named),
}

/// One of a few choices, each with a name.
trait Named {
    fn name(&self) -> &'static str;
    /// Returns false if there is no choice with this name.
    fn set(&mut self, name: &str) -> bool;
}

macro_rules! named {
    ($kind:ident { $($choice:ident: $name:literal),+ $(,)? }) => {
        impl Named for $kind {
            fn name(&self) -> &'static str {
                match self {
                    $(Self::$choice => $name,)+
                }
            }

            fn set(&mut self, name: &str) -> bool {
                *self = match name {
                    $($name => Self::$choice,)+
                    _ => return false,
                };
                true
            }
        }
    };
}

named!(Kind {
    Bin: "hollow bin",
    ShadowBox: "shadow box",
    Baseplate: "baseplate"
});
named!(Side {
    Back: "back",
    Front: "front",
    Left: "left",
    Right: "right"
});
named!(LengthEdging {
    Both: "both",
    Left: "left",
    Right: "right"
});
named!(WidthEdging {
    Both: "both",
    Front: "front",
    Back: "back"
});
named!(TabPosition {
    Recessed: "recessed",
    TopAligned: "top aligned",
    BottomAligned: "bottom aligned",
});
named!(TextStyle {
    Raised: "raised",
    Engraved: "engraved"
});
named!(Paper {
    A4: "A4",
    Letter: "Letter"
});
named!(VersionCheck {
    Ask: "ask",
    On: "on",
    Off: "off"
});

impl Value<'_> {
    fn write(&self) -> String {
        match self {
            Self::Switch(value) => if **value { "on" } else { "off" }.to_owned(),
            Self::Whole(value, _) => value.to_string(),
            Self::Number(value, _) => value.to_string(),
            Self::Colour(value) => colour_code(**value),
            Self::Text(value, _) => value.trim().to_owned(),
            Self::Name(value) => value.name().to_owned(),
        }
    }

    /// Returns false if the text makes no sense, and then changes nothing. Numbers
    /// are kept within what the app allows.
    fn read(self, text: &str) -> bool {
        match self {
            Self::Switch(value) => {
                *value = match text {
                    "on" => true,
                    "off" => false,
                    _ => return false,
                };
            }
            Self::Whole(value, range) => {
                let Ok(number) = text.parse::<u32>() else {
                    return false;
                };
                *value = number.clamp(*range.start(), *range.end());
            }
            Self::Number(value, range) => {
                let Some(number) = text.parse::<f64>().ok().filter(|n| n.is_finite()) else {
                    return false;
                };
                *value = number.clamp(*range.start(), *range.end());
            }
            Self::Colour(value) => {
                let Some(colour) = read_colour(text) else {
                    return false;
                };
                *value = colour;
            }
            Self::Text(value, longest) => {
                *value = text
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(longest)
                    .collect();
            }
            Self::Name(value) => return value.set(text),
        }
        true
    }
}

/// The most that text can stand out or go in, on any tab.
pub fn deepest_of_all() -> f64 {
    let styles = [TextStyle::Raised, TextStyle::Engraved];
    let tabs = TabPosition::ALL.into_iter().flat_map(|position| {
        styles.map(|style| {
            deepest_text(position, style, false).max(deepest_text(position, style, true))
        })
    });
    tabs.fold(SHALLOWEST_TEXT, f64::max)
}

impl Settings {
    /// Those of a new installation, but with the user's answer about new versions.
    pub fn original(&self) -> Self {
        Self {
            version_check: self.version_check,
            ..Self::default()
        }
    }

    /// Every value with its name in the file. Taking the settings apart without `..`
    /// means that a new value cannot be forgotten here.
    fn each(&mut self, mut visit: impl FnMut(&'static str, Value<'_>)) {
        use Value::{Colour, Name, Number, Switch, Text, Whole};

        let Self {
            kind,
            units:
                BinUnits {
                    length,
                    width,
                    height,
                },
            colours: Colours { body, text },
            density,
            infill,
            maximised,
            window: [window_width, window_height],
            view: [turn, tilt],
            stacking_lip,
            label_tab,
            scoop,
            scoop_radius,
            magnet_holes,
            magnet:
                Magnet {
                    diameter: magnet_diameter,
                    thickness,
                },
            fit_drawer,
            drawer:
                Drawer {
                    length: drawer_length,
                    width: drawer_width,
                    space,
                    length_edging,
                    width_edging,
                },
            screw_holes,
            screw:
                Screw {
                    diameter: screw_diameter,
                    head_diameter,
                },
            split,
            bed:
                Bed {
                    length: bed_length,
                    width: bed_width,
                },
            label,
            shadow_lip,
            clearance,
            new_items,
            photo: PhotoSettings { paper, sensitivity },
            version_check,
        } = self;
        let LabelChoices {
            side,
            position,
            text: label_text,
            font,
            bold,
            italic,
            underlined,
            size,
            style,
            depth,
        } = label;
        let NewItems {
            depth: pocket_depth,
            finger_scoop,
            scoop_width,
            scoop_past,
            gap,
        } = new_items;
        let (min, max) = (BinUnits::MIN, MAX_UNITS);
        let narrow = Screw {
            diameter: *Screw::DIAMETERS.start(),
            head_diameter: 0.0,
        };

        visit("part", Name(kind));
        visit("length", Whole(length, min.length..=max.length));
        visit("width", Whole(width, min.width..=max.width));
        visit("height", Whole(height, min.height..=max.height));
        visit("colour", Colour(body));
        visit("filament density", Number(density, DENSITIES));
        visit("infill", Whole(infill, INFILLS));
        visit("maximised", Switch(maximised));
        visit("window width", Whole(window_width, WINDOW_WIDTHS));
        visit("window height", Whole(window_height, WINDOW_HEIGHTS));
        visit("view turn", Number(turn, VIEW_TURNS));
        visit("view tilt", Number(tilt, VIEW_TILTS));
        visit("check for new versions", Name(version_check));

        visit("stacking lip", Switch(stacking_lip));
        visit("label tab", Switch(label_tab));
        visit("scoop", Switch(scoop));
        let radii = SMALLEST_SCOOP..=largest_scoop(max);
        visit("scoop radius", Number(scoop_radius, radii));
        visit("magnet holes", Switch(magnet_holes));
        visit(
            "magnet diameter",
            Number(magnet_diameter, Magnet::DIAMETERS),
        );
        visit("magnet thickness", Number(thickness, Magnet::THICKNESSES));
        visit("fit to drawer", Switch(fit_drawer));
        visit("drawer length", Number(drawer_length, DRAWERS));
        visit("drawer width", Number(drawer_width, DRAWERS));
        visit("drawer space", Number(space, SPACES));
        visit("drawer length edging", Name(length_edging));
        visit("drawer width edging", Name(width_edging));
        visit("screw holes", Switch(screw_holes));
        visit("screw diameter", Number(screw_diameter, Screw::DIAMETERS));
        visit(
            "screw head diameter",
            Number(head_diameter, narrow.head_diameters()),
        );
        visit("split baseplates", Switch(split));
        visit("bed length", Number(bed_length, BEDS));
        visit("bed width", Number(bed_width, BEDS));

        visit("label side", Name(side));
        visit("label position", Name(position));
        visit("label text", Text(label_text, LONGEST_TEXT));
        visit("label font", Text(font, 1000));
        visit("label bold", Switch(bold));
        visit("label italic", Switch(italic));
        visit("label underline", Switch(underlined));
        visit("label style", Name(style));
        visit("label size", Number(size, TEXT_SIZES));
        let depths = SHALLOWEST_TEXT..=deepest_of_all();
        visit("label text height", Number(depth, depths));
        visit("label text colour", Colour(text));

        visit("shadow box stacking lip", Switch(shadow_lip));
        visit("clearance", Number(clearance, CLEARANCES));
        let pockets = SHALLOWEST_POCKET..=deepest_pocket(max);
        visit("pocket depth", Number(pocket_depth, pockets));
        visit("finger scoop", Switch(finger_scoop));
        let widths = NARROWEST_FINGER_SCOOP..=WIDEST_SCOOP;
        visit("finger scoop width", Number(scoop_width, widths));
        visit("finger scoop past item", Number(scoop_past, GAPS));
        visit("space between items", Number(gap, GAPS));
        visit("paper", Name(paper));
        visit("sensitivity", Number(sensitivity, SENSITIVITIES));
    }

    fn to_text(&self) -> String {
        let mut text = "# Settings of Gridfinity Generator\n".to_owned();
        self.clone().each(|name, value| {
            text.push_str(format!("{name} = {}", value.write()).trim_end());
            text.push('\n');
        });
        text
    }

    /// Returns the names of any values that make no sense as well. Those that are
    /// missing or make no sense are as they are in a new installation.
    fn from_text(text: &str) -> (Self, Vec<&'static str>) {
        let lines = text.lines().filter(|line| !line.starts_with('#'));
        let lines = lines.filter_map(|line| line.split_once('='));
        let values: HashMap<_, _> = lines
            .map(|(name, value)| (name.trim(), value.trim()))
            .collect();
        let mut settings = Self::default();
        let mut wrong = Vec::new();
        settings.each(|name, value| {
            if let Some(text) = values.get(name)
                && !value.read(text)
            {
                wrong.push(name);
            }
        });
        (settings, wrong)
    }

    /// Reads the file. Returns a message for the user as well if something is wrong
    /// with it.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let text = match fs::read(path) {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(error) if error.kind() == ErrorKind::NotFound => return Self::default().into(),
            Err(error) => {
                let message = format!("Could not read {}: {error}", path.display());
                return (Self::default(), Some(message));
            }
        };
        let (settings, wrong) = Self::from_text(&text);
        let message = (!wrong.is_empty()).then(|| {
            let wrong = wrong.join(", ");
            format!("These settings could not be read, so they are back to the original: {wrong}")
        });
        (settings, message)
    }

    /// Returns a message for the user if it fails.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
        folder
            .and_then(|()| replace_file(path, self.to_text().as_bytes()))
            .map_err(|error| format!("Could not save the settings in {}: {error}", path.display()))
    }
}

impl From<Settings> for (Settings, Option<String>) {
    fn from(settings: Settings) -> Self {
        (settings, None)
    }
}

/// Where the settings are kept, or `None` if there is no home folder.
pub fn file() -> Option<PathBuf> {
    let folder = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(folder.join("gridfinity-generator").join("settings.txt"))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::temp_dir::TempDir;

    /// Settings that are all different from the original ones.
    pub fn changed() -> Settings {
        let mut settings = Settings::default();
        settings.each(|name, value| match value {
            Value::Switch(value) => *value ^= true,
            Value::Whole(value, _) => *value += 1,
            Value::Number(value, range) => {
                let less = *value - 0.25;
                *value = if range.contains(&less) {
                    less
                } else {
                    *value + 0.25
                };
            }
            Value::Colour(value) => *value = value.map(|v| v ^ 0x5a),
            Value::Text(value, _) => *value = format!("My {name} = #1"),
            Value::Name(value) => {
                let old = value.name();
                let others = [
                    "baseplate",
                    "left",
                    "front",
                    "top aligned",
                    "engraved",
                    "Letter",
                    "off",
                ];
                assert!(others.iter().any(|name| value.set(name)) && value.name() != old);
            }
        });
        settings
    }

    #[test]
    fn every_setting_is_kept() {
        let dir = TempDir::new("settings");
        let path = dir.0.join("new folder").join("settings.txt");
        assert_eq!(Settings::load(&path), (Settings::default(), None));
        let changed = changed();
        changed.save(&path).unwrap();
        assert_eq!(Settings::load(&path), (changed.clone(), None));

        // Every value is really different, and has a name of its own.
        let (original, changed) = (Settings::default().to_text(), changed.to_text());
        let pairs = original.lines().zip(changed.lines()).skip(1);
        assert!(pairs.clone().all(|(a, b)| a != b));
        let names = pairs.clone().map(|(a, _)| a.split_once('=').unwrap().0);
        let count = names.clone().count();
        assert_eq!(names.collect::<std::collections::HashSet<_>>().len(), count);
    }

    #[test]
    fn a_damaged_file_loses_as_little_as_possible() {
        let text = "\u{feff}nonsense\nlength = 4\nwidth = many\nheight=100000\n\
                    colour = #12\nclearance = NaN\nunknown = 3\nlabel tab = on\r\npart =\n";
        let (settings, wrong) = Settings::from_text(text);
        let mut expected = Settings {
            label_tab: true,
            ..Settings::default()
        };
        expected.units.length = 4;
        expected.units.height = MAX_UNITS.height;
        assert_eq!(settings, expected);
        assert_eq!(wrong, ["part", "width", "colour", "clearance"]);
    }

    #[test]
    fn the_original_settings_are_allowed() {
        Settings::default().each(|name, value| match value {
            Value::Whole(value, range) => assert!(range.contains(value), "{name}"),
            Value::Number(value, range) => assert!(range.contains(value), "{name}"),
            _ => {}
        });
    }
}
