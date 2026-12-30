//! The files that keep a part, with everything about it.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use gridfinity::{
    BinUnits, Drawer, FingerScoop, Item, Magnet, NARROWEST_FINGER_SCOOP, SHALLOWEST_POCKET,
    SHALLOWEST_TEXT, SMALLEST_SCOOP, Screw, deepest_pocket, largest_scoop,
};

use crate::app::MAX_UNITS;
use crate::bed::Splits;
use crate::drawer::{DRAWERS, SPACES};
use crate::label::{LONGEST_TEXT, LabelChoices, TEXT_SIZES};
use crate::part::Colours;
use crate::save::{replace_file, with_extension};
use crate::settings::{Settings, all_heads, deepest_of_all};
use crate::shadow::{CLEARANCES, WIDEST_SCOOP};
use crate::snapshot::Snapshot;
use crate::value::Value;

pub const EXTENSION: &str = "gridfinity";

/// The format that this version of the app writes. It reads this one and all before it.
/// Raise it whenever a value is added or means something else, so that older versions of
/// the app do not open a part that they would change.
const FORMAT: u32 = 2;
/// The values that are not in the first format, each with the format that it came with.
/// Older files get them from [`blank`].
const ADDED: [(&str, u32); 2] = [("split bin", 2), ("split shadow box", 2)];

// Files can come from anyone, so everything has a limit. These are far more than real
// parts have, but not enough to stop the app from responding.
/// In bytes.
const LARGEST_FILE: u64 = 4 * 1024 * 1024;
const MOST_ITEMS: usize = 500;
/// In all outlines together.
const MOST_POINTS: usize = 20_000;
/// How often lines may cross, as each crossing makes the part more complicated.
const MOST_CROSSINGS: usize = 100_000;
/// How far points of an outline are from zero, before the item is scaled.
const OUTLINES: std::ops::RangeInclusive<f64> = -1000.0..=1000.0;
/// The length of an item, in millimetres.
const LENGTHS: std::ops::RangeInclusive<f64> = 1.0..=2000.0;
/// Where items and finger scoops can be. Copies of an item can end up far away.
const FARTHEST: f64 = 100_000.0;
const POSITIONS: std::ops::RangeInclusive<f64> = -FARTHEST..=FARTHEST;
const TURNS: std::ops::RangeInclusive<f64> = 0.0..=360.0;

/// What a part is before a file is read. A value that is not in an older format has to
/// be here as it was for all parts then, whatever the settings start as now.
fn blank() -> Snapshot {
    Snapshot::new(&Settings::default(), Vec::new())
}

/// Every value of the part with its name in the file, but not the items. Taking it apart
/// without `..` means that a new value cannot be forgotten here.
fn each_value(
    part: &mut Snapshot,
    mut visit: impl FnMut(&'static str, Value<'_>) -> Result<(), String>,
) -> Result<(), String> {
    use Value::{Colour, Name, Number, Quoted, Switch, Whole};

    let Snapshot {
        kind,
        units: BinUnits {
            length,
            width,
            height,
        },
        colours: Colours { body, text },
        magnet_holes,
        magnet: Magnet {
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
        screw: Screw {
            diameter: screw_diameter,
            head_diameter,
        },
        splits:
            Splits {
                bin: split_bin,
                shadow_box: split_shadow_box,
                baseplate: split_baseplate,
            },
        stacking_lip,
        scoop,
        scoop_radius,
        label_tab,
        label:
            LabelChoices {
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
            },
        shadow_lip,
        clearance,
        items: _,
    } = part;
    let (min, max) = (BinUnits::MIN, MAX_UNITS);

    visit("part", Name(kind))?;
    visit("length", Whole(length, min.length..=max.length))?;
    visit("width", Whole(width, min.width..=max.width))?;
    visit("height", Whole(height, min.height..=max.height))?;
    visit("colour", Colour(body))?;
    visit("stacking lip", Switch(stacking_lip))?;
    visit("label tab", Switch(label_tab))?;
    visit("scoop", Switch(scoop))?;
    let radii = SMALLEST_SCOOP..=largest_scoop(max);
    visit("scoop radius", Number(scoop_radius, radii))?;
    visit("magnet holes", Switch(magnet_holes))?;
    let diameters = Magnet::DIAMETERS;
    visit("magnet diameter", Number(magnet_diameter, diameters))?;
    visit("magnet thickness", Number(thickness, Magnet::THICKNESSES))?;
    visit("fit to drawer", Switch(fit_drawer))?;
    visit("drawer length", Number(drawer_length, DRAWERS))?;
    visit("drawer width", Number(drawer_width, DRAWERS))?;
    visit("drawer space", Number(space, SPACES))?;
    visit("drawer length edging", Name(length_edging))?;
    visit("drawer width edging", Name(width_edging))?;
    visit("screw holes", Switch(screw_holes))?;
    visit("screw diameter", Number(screw_diameter, Screw::DIAMETERS))?;
    visit("screw head diameter", Number(head_diameter, all_heads()))?;
    visit("split baseplate", Switch(split_baseplate))?;
    visit("split bin", Switch(split_bin))?;
    visit("split shadow box", Switch(split_shadow_box))?;
    visit("label side", Name(side))?;
    visit("label position", Name(position))?;
    visit("label text", Quoted(label_text, LONGEST_TEXT))?;
    visit("label font", Quoted(font, 1000))?;
    visit("label bold", Switch(bold))?;
    visit("label italic", Switch(italic))?;
    visit("label underline", Switch(underlined))?;
    visit("label style", Name(style))?;
    visit("label size", Number(size, TEXT_SIZES))?;
    let depths = SHALLOWEST_TEXT..=deepest_of_all();
    visit("label text height", Number(depth, depths))?;
    visit("label text colour", Colour(text))?;
    visit("shadow box stacking lip", Switch(shadow_lip))?;
    visit("clearance", Number(clearance, CLEARANCES))
}

/// Every value of an item with its name in the file, in the same way.
fn each_item_value(
    item: &mut Item,
    mut visit: impl FnMut(&'static str, Value<'_>) -> Result<(), String>,
) -> Result<(), String> {
    use Value::{Number, Outline, Switch};

    let Item {
        outline,
        scale,
        position: [x, y],
        turn,
        depth,
        finger_scoop,
    } = item;
    visit("outline", Outline(outline, OUTLINES))?;
    visit("scale", Number(scale, 0.0..=LENGTHS.end() * 1000.0))?;
    visit("right", Number(x, POSITIONS))?;
    visit("back", Number(y, POSITIONS))?;
    visit("turn", Number(turn, TURNS))?;
    let depths = SHALLOWEST_POCKET..=deepest_pocket(MAX_UNITS);
    visit("pocket depth", Number(depth, depths))?;

    let mut has_scoop = finger_scoop.is_some();
    visit("finger scoop", Switch(&mut has_scoop))?;
    if !has_scoop {
        *finger_scoop = None;
        return Ok(());
    }
    let FingerScoop {
        position: [along, across],
        turn,
        length,
        width,
    } = finger_scoop.get_or_insert(FingerScoop {
        position: [0.0; 2],
        turn: 0.0,
        length: 0.0,
        width: 0.0,
    });
    visit("scoop along", Number(along, POSITIONS))?;
    visit("scoop across", Number(across, POSITIONS))?;
    visit("scoop turn", Number(turn, TURNS))?;
    let widths = NARROWEST_FINGER_SCOOP..=WIDEST_SCOOP;
    visit("scoop length", Number(length, *widths.start()..=10_000.0))?;
    visit("scoop width", Number(width, widths))
}

fn to_text(part: &Snapshot) -> String {
    fn add(text: &mut String, name: &str, value: &Value<'_>) -> Result<(), String> {
        text.push_str(&format!("{name} = {}\n", value.write()));
        Ok(())
    }
    let mut text = format!("# Project of Gridfinity Generator\nformat = {FORMAT}\n");
    let mut part = part.clone();
    // Writing cannot fail.
    let _ = each_value(&mut part, |name, value| add(&mut text, name, &value));
    for item in &mut part.items {
        text.push_str("\n[item]\n");
        let _ = each_item_value(item, |name, value| add(&mut text, name, &value));
    }
    text.push_str("\n[end]\n");
    text
}

/// The values of the part, or of one item.
#[derive(Default)]
struct Section<'a>(BTreeMap<&'a str, &'a str>);

impl<'a> Section<'a> {
    /// Reads the lines up to the next line in brackets, and returns that as well.
    fn read(lines: &mut impl Iterator<Item = &'a str>) -> Result<(Self, &'a str), String> {
        let mut section = Self::default();
        for line in lines {
            if line.starts_with('[') {
                return Ok((section, line));
            }
            let Some((name, value)) = line.split_once('=') else {
                return Err(damaged("a line in it makes no sense"));
            };
            let name = name.trim_end();
            if section.0.insert(name, value.trim_start()).is_some() {
                return Err(damaged(&format!("“{}” is in it twice", short(name))));
            }
        }
        Err(damaged("its end is missing"))
    }

    /// Reads one value. `format` is that of the file, and `since` the one that the value
    /// came with.
    fn take(
        &mut self,
        name: &str,
        value: Value<'_>,
        format: u32,
        since: u32,
    ) -> Result<(), String> {
        match self.0.remove(name) {
            Some(text) if value.read_exactly(text) => Ok(()),
            Some(text) => {
                let text = short(text);
                Err(damaged(&format!("“{name}” cannot be “{text}”")))
            }
            None if format < since => Ok(()),
            None => Err(damaged(&format!("“{name}” is missing"))),
        }
    }

    /// Makes sure that every value was used.
    fn finish(self) -> Result<(), String> {
        match self.0.keys().next() {
            Some(name) => Err(damaged(&format!("“{}” means nothing", short(name)))),
            None => Ok(()),
        }
    }
}

fn damaged(why: &str) -> String {
    format!("The file is damaged: {why}.")
}

/// The start of something in a file, to show in a message.
fn short(text: &str) -> String {
    let printable = text.chars().filter(|c| !c.is_control());
    let mut start: String = printable.take(30).collect();
    if start.len() < text.len() {
        start.push('…');
    }
    start
}

/// Reads what [`to_text`] wrote, in this version of the app or an older one. Returns a
/// message for the user if anything at all is wrong.
fn from_text(text: &str) -> Result<Snapshot, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let lines = text.lines().map(str::trim);
    let mut lines = lines.filter(|line| !line.is_empty() && !line.starts_with('#'));
    // Before anything else, as another format may look different.
    let format = lines.next().and_then(|line| line.split_once('='));
    let format = format.filter(|(name, _)| name.trim_end() == "format");
    let format: u32 = format
        .and_then(|(_, number)| number.trim_start().parse().ok())
        .filter(|&format| format > 0)
        .ok_or("It is not a project of Gridfinity Generator.")?;
    if format > FORMAT {
        return Err(
            "It was saved by a newer version of Gridfinity Generator. Update the app to open it."
                .to_owned(),
        );
    }

    let since = |name: &str| {
        let added = ADDED.iter().find(|(added, _)| *added == name);
        added.map_or(1, |&(_, since)| since)
    };
    let mut part = blank();
    let (mut section, mut next) = Section::read(&mut lines)?;
    each_value(&mut part, |name, value| {
        section.take(name, value, format, since(name))
    })?;
    section.finish()?;
    let mut points = 0;
    while next == "[item]" {
        if part.items.len() == MOST_ITEMS {
            return Err(format!("It has more than {MOST_ITEMS} items."));
        }
        (section, next) = Section::read(&mut lines)?;
        let mut item = Item {
            outline: [].into(),
            scale: 1.0,
            position: [0.0; 2],
            turn: 0.0,
            depth: 0.0,
            finger_scoop: None,
        };
        each_item_value(&mut item, |name, value| {
            section.take(name, value, format, since(name))
        })?;
        section.finish()?;
        points += item.outline.len();
        if points > MOST_POINTS {
            return Err(format!(
                "The outlines of its items have more than {MOST_POINTS} points."
            ));
        }
        check_item(&item)?;
        part.items.push(item);
    }
    if next != "[end]" || lines.next().is_some() {
        return Err(damaged("a line in it makes no sense"));
    }
    if crossings(&part.items) > MOST_CROSSINGS {
        return Err("Its items cross each other too often.".to_owned());
    }
    Ok(part)
}

/// Checks what the values of an item come to together.
fn check_item(item: &Item) -> Result<(), String> {
    let reach = |points: &[[f64; 2]]| {
        let reach = points
            .iter()
            .flatten()
            .fold(0.0, |a: f64, b| a.max(b.abs()));
        reach * item.scale
    };
    let corners: HashSet<_> = item.outline.iter().map(|p| p.map(f64::to_bits)).collect();
    if corners.len() < 3
        || !LENGTHS.contains(&(item.outline_length() * item.scale))
        || reach(&item.outline) > 10.0 * LENGTHS.end()
    {
        return Err(damaged("the outline of an item has an impossible size"));
    }
    if let Some(scoop) = item.finger_scoop
        && (scoop.length < scoop.width || reach(&[scoop.position]) > FARTHEST)
    {
        return Err(damaged("a finger scoop has an impossible size or place"));
    }
    Ok(())
}

/// Roughly how often the lines of the pockets cross. Stops counting past
/// [`MOST_CROSSINGS`].
fn crossings(items: &[Item]) -> usize {
    /// Finger scoops curve down in this many steps, each with a line round it.
    const SCOOP_LINES: usize = 8;

    let outlines = items.iter().flat_map(|item| {
        let scoop = item.scoop_outline().map(|outline| (outline, SCOOP_LINES));
        [(item.placed(), 1)].into_iter().chain(scoop)
    });
    let mut lines: Vec<([[f64; 2]; 2], usize)> = Vec::new();
    for (outline, count) in outlines {
        let next = outline.iter().cycle().skip(1);
        lines.extend(outline.iter().zip(next).map(|(&a, &b)| {
            let line = if a[0] <= b[0] { [a, b] } else { [b, a] };
            (line, count)
        }));
    }
    lines.sort_by(|(a, _), (b, _)| a[0][0].total_cmp(&b[0][0]));
    let side = |[a, b]: [[f64; 2]; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let mut crossings = 0;
    for (i, &(line, count)) in lines.iter().enumerate() {
        let others = lines[i + 1..].iter();
        for &(other, other_count) in others.take_while(|(other, _)| other[0][0] <= line[1][0]) {
            // Lines that only meet at their ends do not count.
            if side(line, other[0]) * side(line, other[1]) < 0.0
                && side(other, line[0]) * side(other, line[1]) < 0.0
            {
                crossings += count * other_count;
            }
        }
        if crossings > MOST_CROSSINGS {
            break;
        }
    }
    crossings
}

/// Reads a project. Returns a message for the user if it cannot be used.
pub fn open(path: &Path) -> Result<Snapshot, String> {
    let read = || {
        // Reading something else, such as a device, might never end.
        if !fs::metadata(path)?.is_file() {
            return Err(std::io::Error::other("it is not a file"));
        }
        let mut contents = Vec::new();
        let file = File::open(path)?;
        file.take(LARGEST_FILE + 1).read_to_end(&mut contents)?;
        Ok(contents)
    };
    let failed = |error: String| format!("Could not open {}: {error}", path.display());
    let contents = read().map_err(|error| failed(error.to_string()))?;
    if contents.len() as u64 > LARGEST_FILE {
        return Err(failed("It is too large to be a project.".to_owned()));
    }
    // What is not text gives the right error after this.
    from_text(&String::from_utf8_lossy(&contents)).map_err(failed)
}

/// Writes a project to a file that the user agreed to. If they typed a new name for it,
/// this adds the extension if that is missing. Returns the path written, or a message to
/// show the user.
pub fn save(path: &Path, part: &Snapshot, is_new_name: bool) -> Result<PathBuf, String> {
    let target = if is_new_name {
        with_extension(path, EXTENSION)?
    } else {
        path.to_owned()
    };
    let failed = |error: String| format!("Could not save {}: {error}", target.display());
    let text = to_text(part);
    // Better no file than one that does not open.
    let too_much = || failed("The part is too complicated for a project.".to_owned());
    if text.len() as u64 > LARGEST_FILE {
        return Err(too_much());
    }
    match from_text(&text) {
        Ok(read) if read == *part => {}
        Ok(_) => return Err(too_much()),
        Err(error) => return Err(failed(error)),
    }
    replace_file(&target, text.as_bytes()).map_err(|error| failed(error.to_string()))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::temp_dir::TempDir;

    /// A shadow box with every value different from what a new part has.
    fn changed() -> Snapshot {
        let mut part = blank();
        each_value(&mut part, |name, value| {
            value.change(name);
            Ok(())
        })
        .unwrap();
        let scoop = FingerScoop {
            position: [0.1 + 0.2, -7.0],
            turn: 1.0 / 3.0,
            length: 41.0,
            width: 20.0,
        };
        let item = Item {
            outline: [[-50.0, -5.0], [50.0, -5.1], [49.0, 5.0], [-48.0, 6.0]].into(),
            scale: 1.07,
            position: [-3.0, 12.5],
            turn: 90.0,
            depth: 12.0,
            finger_scoop: Some(scoop),
        };
        let mut other = item.clone();
        each_item_value(&mut other, |name, value| {
            value.change(name);
            Ok(())
        })
        .unwrap();
        // That switched it off.
        assert_eq!(other.finger_scoop, None);
        part.items = vec![item, other];
        part
    }

    #[test]
    fn everything_about_a_part_is_kept_exactly() {
        let dir = TempDir::new("project");
        for (name, part) in [("new", blank()), ("changed", changed())] {
            let path = save(&dir.0.join(name), &part, true).unwrap();
            assert_eq!(path, dir.0.join(name).with_extension(EXTENSION));
            assert_eq!(open(&path).as_ref(), Ok(&part));
            // Numbers are the same to the last bit, so writing them again is no change.
            let text = fs::read_to_string(&path).unwrap();
            assert_eq!(to_text(&open(&path).unwrap()), text);
            assert_eq!(save(&path, &part, false), Ok(path));
        }

        // Every value is really different, and has a name of its own.
        let (original, changed) = (to_text(&blank()), to_text(&changed()));
        let values = |text: &str| -> Vec<String> {
            let part = text.split("\n\n").next().unwrap();
            part.lines().skip(2).map(str::to_owned).collect()
        };
        let (original, changed) = (values(&original), values(&changed));
        assert_eq!(original.len(), changed.len());
        assert!(original.iter().zip(&changed).all(|(a, b)| a != b));
        let names: HashSet<_> = original.iter().map(|line| line.split_once('=')).collect();
        assert_eq!(names.len(), original.len());
    }

    /// A file of the first format. Never change this, as people have such files.
    const FIRST_FORMAT: &str = r##"# Project of Gridfinity Generator
format = 1
part = baseplate
length = 2
width = 2
height = 4
colour = #A5A5A5
stacking lip = off
label tab = on
scoop = on
scoop radius = 9.75
magnet holes = on
magnet diameter = 5.75
magnet thickness = 1.75
fit to drawer = on
drawer length = 199.75
drawer width = 149.75
drawer space = 0.75
drawer length edging = left
drawer width edging = front
screw holes = on
screw diameter = 2.75
screw head diameter = 5.75
split baseplate = on
label side = left
label position = top aligned
label text = " \\ "label text"\u0009= #1 "
label font = " \\ "label font"\u0009= #1 "
label bold = on
label italic = on
label underline = on
label style = engraved
label size = 4.75
label text height = 0.35
label text colour = #5A5A5A
shadow box stacking lip = on
clearance = 0.25

[item]
outline = -50 -5, 50 -5.1, 49 5, -48 6
scale = 1.07
right = -3
back = 12.5
turn = 90
pocket depth = 12
finger scoop = on
scoop along = 0.30000000000000004
scoop across = -7
scoop turn = 0.3333333333333333
scoop length = 41
scoop width = 20

[item]
outline = -16.666666666666668 -1.6666666666666667, 16.666666666666668 -1.7, 16.333333333333332 1.6666666666666667, -16 2
scale = 0.8200000000000001
right = -3.25
back = 12.25
turn = 89.75
pocket depth = 11.75
finger scoop = off

[end]
"##;

    /// A file of the second format, which added cutting bins and shadow boxes. Never change this, as people have such files.
    const SECOND_FORMAT: &str = r##"# Project of Gridfinity Generator
format = 2
part = baseplate
length = 2
width = 2
height = 4
colour = #A5A5A5
stacking lip = off
label tab = on
scoop = on
scoop radius = 9.75
magnet holes = on
magnet diameter = 5.75
magnet thickness = 1.75
fit to drawer = on
drawer length = 199.75
drawer width = 149.75
drawer space = 0.75
drawer length edging = left
drawer width edging = front
screw holes = on
screw diameter = 2.75
screw head diameter = 5.75
split baseplate = on
split bin = on
split shadow box = on
label side = left
label position = top aligned
label text = " \\ "label text"\u0009= #1 "
label font = " \\ "label font"\u0009= #1 "
label bold = on
label italic = on
label underline = on
label style = engraved
label size = 4.75
label text height = 0.35
label text colour = #5A5A5A
shadow box stacking lip = on
clearance = 0.25

[item]
outline = -50 -5, 50 -5.1, 49 5, -48 6
scale = 1.07
right = -3
back = 12.5
turn = 90
pocket depth = 12
finger scoop = on
scoop along = 0.30000000000000004
scoop across = -7
scoop turn = 0.3333333333333333
scoop length = 41
scoop width = 20

[item]
outline = -16.666666666666668 -1.6666666666666667, 16.666666666666668 -1.7, 16.333333333333332 1.6666666666666667, -16 2
scale = 0.8200000000000001
right = -3.25
back = 12.25
turn = 89.75
pocket depth = 11.75
finger scoop = off

[end]
"##;

    #[test]
    fn files_of_the_first_format_open_the_same_for_ever() {
        let mut expected = changed();
        // Bins and shadow boxes were never cut.
        expected.splits.bin = false;
        expected.splits.shadow_box = false;
        assert_eq!(from_text(FIRST_FORMAT), Ok(expected));
    }

    #[test]
    fn files_of_the_second_format_open_the_same_for_ever() {
        let part = from_text(SECOND_FORMAT).unwrap();
        assert_eq!(part, changed());
        // This fails if the file has other values now. Raise `FORMAT` then, add the new
        // values to `ADDED`, and add a file and a test for the new format.
        assert_eq!(FORMAT, 2);
        assert_eq!(to_text(&part), SECOND_FORMAT);
    }

    #[test]
    fn windows_line_ends_and_comments_change_nothing() {
        let text = SECOND_FORMAT.replace('\n', "\r\n");
        let text = format!("\u{feff}# A comment\r\n\r\n{text}\r\n");
        assert_eq!(from_text(&text), from_text(SECOND_FORMAT));
    }

    #[test]
    fn values_from_later_formats_are_only_missing_in_older_files() {
        let mut section = Section::default();
        let mut number = 5;
        let mut take = |format| section.take("new", Value::Whole(&mut number, 0..=9), format, 3);
        assert_eq!(take(2), Ok(()));
        assert!(take(3).unwrap_err().contains("“new” is missing"));
        assert_eq!(number, 5);
    }

    #[test]
    fn files_that_make_no_sense_are_refused_with_a_reason() {
        let change = |from: &str, to: &str| {
            assert!(SECOND_FORMAT.contains(from), "{from}");
            SECOND_FORMAT.replacen(from, to, 1)
        };
        let not_a_project = "not a project";
        for (text, reason) in [
            (String::new(), not_a_project),
            ("solid bin".to_owned(), not_a_project),
            ("length = 1".to_owned(), not_a_project),
            ("\u{0}\u{fffd}=\n".repeat(100), not_a_project),
            (change("format = 2", "format = 0"), not_a_project),
            ("format = 3\nnobody = knows".to_owned(), "Update the app"),
            (
                change("length = 2", "length = 24"),
                "“length” cannot be “24”",
            ),
            (change("length = 2", "length = 0"), "“length” cannot be"),
            (change("length = 2", ""), "“length” is missing"),
            (change("length = 2", "length = 2\nlength = 2"), "twice"),
            (change("length = 2", "length = 2\nsize = 2"), "“size” means"),
            (change("length = 2", "length"), "a line"),
            (change("scoop radius = 9.75", "scoop radius = NaN"), "NaN"),
            (change("clearance = 0.25", "clearance = inf"), "inf"),
            (change("part = baseplate", "part = lid"), "“part”"),
            (change("scale = 1.07", "scale = 1e300"), "“scale”"),
            (change("scale = 1.07", "scale = 0"), "impossible size"),
            (change("scale = 1.07", "scale = 100"), "impossible size"),
            (change("right = -3", "right = 1e9"), "“right”"),
            (
                change("scoop width = 20", "scoop width = 42"),
                "finger scoop",
            ),
            (
                change("scoop width = 20", "scoop width = 2"),
                "“scoop width”",
            ),
            (
                change("scoop along = 0", "scoop along = 99999"),
                "finger scoop",
            ),
            (
                change("50 -5.1, ", "50, "),
                "“outline” cannot be “-50 -5, 50, 49 5",
            ),
            (change("50 -5.1, 49 5, -48 6", "50 -5"), "impossible size"),
            (change("[item]", "[other]"), "a line"),
            (change("[end]", "[end]\n[end]"), "a line"),
            (change("[end]", ""), "end is missing"),
        ] {
            let error = from_text(&text).map(|_| text).unwrap_err();
            assert!(error.contains(reason), "{reason}: {error}");
            assert!(error.len() < 200, "{error}");
        }
    }

    #[test]
    fn no_start_of_a_file_is_taken_for_all_of_it() {
        let whole = SECOND_FORMAT.trim_end();
        for (end, _) in whole.char_indices() {
            assert!(from_text(&whole[..end]).is_err(), "{end}");
        }
    }

    /// A round item with this many points.
    fn round(count: usize) -> Item {
        let point = |i: usize| {
            let (sin, cos) = (i as f64 / count as f64 * std::f64::consts::TAU).sin_cos();
            [20.0 * cos, 20.0 * sin]
        };
        Item {
            outline: (0..count).map(point).collect(),
            finger_scoop: None,
            ..changed().items[0].clone()
        }
    }

    #[test]
    fn there_is_a_limit_to_how_much_a_file_can_have() {
        let with = |items: Vec<Item>| {
            let part = Snapshot { items, ..blank() };
            from_text(&to_text(&part)).map(|_| ())
        };
        // Apart, in the same place, and one outline that crosses itself.
        let mut apart: Vec<_> = (0..MOST_ITEMS).map(|_| round(40)).collect();
        for (i, item) in apart.iter_mut().enumerate() {
            item.position[0] = 50.0 * i as f64;
        }
        assert_eq!(with(apart.clone()), Ok(()));
        apart.push(round(3));
        assert!(with(apart).unwrap_err().contains("more than 500 items"));
        assert_eq!(with(vec![round(MOST_POINTS)]), Ok(()));
        let error = with(vec![round(MOST_POINTS), round(3)]).unwrap_err();
        assert!(error.contains("more than 20000 points"), "{error}");
        let mut star = round(1001);
        star.outline = (0..1001).map(|i| star.outline[i * 500 % 1001]).collect();
        let error = with(vec![star]).unwrap_err();
        assert!(error.contains("too often"), "{error}");
        let crossed: Vec<_> = (0..100)
            .map(|i| {
                let mut item = changed().items[0].clone();
                item.turn = f64::from(i);
                item.finger_scoop.as_mut().unwrap().turn = f64::from(i);
                item
            })
            .collect();
        let error = with(crossed).unwrap_err();
        assert!(error.contains("too often"), "{error}");
    }

    #[test]
    fn strange_outlines_that_are_allowed_can_be_built() {
        let outlines: [&[[f64; 2]]; 5] = [
            // Clockwise, crossing itself, going back over itself, without a width, and
            // thin.
            &[[0.0, 0.0], [0.0, 20.0], [20.0, 20.0], [20.0, 0.0]],
            &[[0.0, 0.0], [20.0, 20.0], [20.0, 0.0], [0.0, 20.0]],
            &[
                [0.0, 0.0],
                [20.0, 0.0],
                [20.0, 9.0],
                [20.0, 0.0],
                [0.0, 0.0],
            ],
            &[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]],
            &[[0.0, 0.0], [20.0, 1e-9], [20.0, 0.0]],
        ];
        for outline in outlines {
            for clearance in [0.0, 5.0] {
                let mut part = Snapshot {
                    items: changed().items,
                    clearance,
                    ..blank()
                };
                part.items[0].outline = outline.into();
                let part = from_text(&to_text(&part)).unwrap();
                let options = gridfinity::ShadowBoxOptions {
                    units: part.units,
                    stacking_lip: false,
                    magnet: None,
                    clearance,
                    items: part.items,
                };
                options.fits(&options.items[0]);
                assert!(!gridfinity::shadow_box(&options).triangles.is_empty());
            }
        }
    }

    #[test]
    fn only_sensible_files_are_read() {
        let dir = TempDir::new("project-files");
        assert!(open(&dir.0).unwrap_err().contains("it is not a file"));
        let path = dir.0.join("part.gridfinity");
        let error = open(&path).unwrap_err();
        assert!(error.starts_with("Could not open"), "{error}");
        let mut large = SECOND_FORMAT.to_owned();
        large.push_str(&" ".repeat(LARGEST_FILE as usize));
        fs::write(&path, large).unwrap();
        assert!(open(&path).unwrap_err().contains("too large"));
        // Such as an STL file.
        fs::write(&path, [0x80, 0xff, 0, 0]).unwrap();
        assert!(open(&path).unwrap_err().contains("not a project"));
    }

    #[test]
    fn a_part_that_would_not_open_again_is_not_saved() {
        let dir = TempDir::new("project-limits");
        let path = dir.0.join("part.gridfinity");
        fs::write(&path, "old").unwrap();
        let part = Snapshot {
            items: vec![round(3); MOST_ITEMS + 1],
            ..blank()
        };
        let error = save(&path, &part, false).unwrap_err();
        assert!(error.starts_with("Could not save"), "{error}");
        assert!(error.contains("more than 500 items"), "{error}");
        assert_eq!(fs::read(&path).unwrap(), b"old");
        assert_eq!(fs::read_dir(&dir.0).unwrap().count(), 1);
    }
}
