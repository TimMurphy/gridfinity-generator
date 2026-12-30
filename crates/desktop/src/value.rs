//! Values as text, for the files that the app reads and writes.

use std::ops::RangeInclusive;
use std::sync::Arc;

use gridfinity::{LengthEdging, Paper, Side, TabPosition, TextStyle, WidthEdging};

use crate::app::Kind;
use crate::new_version::VersionCheck;
use crate::part::{colour_code, read_colour};

/// One value, for reading and writing it as text.
pub enum Value<'a> {
    Switch(&'a mut bool),
    Whole(&'a mut u32, RangeInclusive<u32>),
    Number(&'a mut f64, RangeInclusive<f64>),
    Colour(&'a mut [u8; 3]),
    /// One line, with the most characters. Spaces at its ends are not kept.
    Text(&'a mut String, usize),
    /// Any text, in quotation marks, with the most characters.
    Quoted(&'a mut String, usize),
    Name(&'a mut dyn Named),
    /// The points of an outline.
    Outline(&'a mut Arc<[[f64; 2]]>, RangeInclusive<f64>),
}

/// One of a few choices, each with a name.
pub trait Named {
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
    pub fn write(&self) -> String {
        match self {
            Self::Switch(value) => if **value { "on" } else { "off" }.to_owned(),
            Self::Whole(value, _) => value.to_string(),
            Self::Number(value, _) => value.to_string(),
            Self::Colour(value) => colour_code(**value),
            Self::Text(value, _) => value.trim().to_owned(),
            Self::Quoted(value, _) => quoted(value),
            Self::Name(value) => value.name().to_owned(),
            Self::Outline(points, _) => {
                let points = points.iter().map(|[x, y]| format!("{x} {y}"));
                points.collect::<Vec<_>>().join(", ")
            }
        }
    }

    /// Like [`Self::read`], but numbers that are not allowed make no sense either.
    pub fn read_exactly(self, text: &str) -> bool {
        let is_allowed = match &self {
            Self::Whole(_, range) => text.parse().is_ok_and(|number| range.contains(&number)),
            Self::Number(_, range) => text.parse().is_ok_and(|number| range.contains(&number)),
            _ => true,
        };
        is_allowed && self.read(text)
    }

    /// Returns false if the text makes no sense, and then changes nothing. Numbers
    /// are kept within what the app allows.
    pub fn read(self, text: &str) -> bool {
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
            Self::Quoted(value, longest) => {
                let Some(text) = unquoted(text).filter(|text| text.chars().count() <= longest)
                else {
                    return false;
                };
                *value = text;
            }
            Self::Name(value) => return value.set(text),
            Self::Outline(points, range) => {
                let number = |text: &str| text.parse().ok().filter(|v| range.contains(v));
                let point = |text: &str| {
                    let (x, y) = text.trim().split_once(' ')?;
                    Some([number(x)?, number(y)?])
                };
                let Some(outline) = text.split(',').map(point).collect() else {
                    return false;
                };
                *points = outline;
            }
        }
        true
    }
}

/// Text in quotation marks, on one line whatever is in it.
fn quoted(text: &str) -> String {
    let mut line = "\"".to_owned();
    for c in text.chars() {
        match c {
            '\\' => line.push_str("\\\\"),
            c if c.is_control() => line.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => line.push(c),
        }
    }
    line.push('"');
    line
}

/// The opposite of [`quoted`], or `None` if that did not write this.
fn unquoted(line: &str) -> Option<String> {
    let mut rest = line.strip_prefix('"')?.strip_suffix('"')?;
    let mut text = String::new();
    while let Some((before, after)) = rest.split_once('\\') {
        text.push_str(before);
        if let Some(after) = after.strip_prefix('\\') {
            text.push('\\');
            rest = after;
        } else {
            let (code, after) = after.strip_prefix('u')?.split_at_checked(4)?;
            text.push(char::from_u32(u32::from_str_radix(code, 16).ok()?)?);
            rest = after;
        }
    }
    Some(text + rest)
}

#[cfg(test)]
impl Value<'_> {
    /// Changes the value to another one that is allowed.
    pub fn change(self, name: &str) {
        match self {
            Self::Switch(value) => *value ^= true,
            Self::Whole(value, _) => *value += 1,
            Self::Number(value, range) => {
                let less = *value - 0.25;
                *value = if range.contains(&less) {
                    less
                } else {
                    *value + 0.25
                };
            }
            Self::Colour(value) => *value = value.map(|v| v ^ 0x5a),
            Self::Text(value, _) => *value = format!("My {name} = #1"),
            Self::Quoted(value, _) => *value = format!(" \\ \"{name}\"\t= #1 "),
            Self::Name(value) => {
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
            Self::Outline(points, _) => {
                *points = points.iter().map(|p| p.map(|v| v / 3.0)).collect();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_text_fits_on_a_line() {
        for text in [
            "",
            " a b ",
            "\"",
            "\\",
            "\\u0041\"\\",
            "a\r\nb\t\u{85}",
            "שלום é 😀",
        ] {
            let line = quoted(text);
            assert_eq!(line.lines().count(), 1);
            assert_eq!(unquoted(&line).as_deref(), Some(text), "{line}");
        }
        for line in [
            "",
            "\"",
            "a",
            "\"a",
            "\"\\\"",
            "\"\\u00\"",
            "\"\\u00é0\"",
            "\"\\ud800\"",
        ] {
            assert_eq!(unquoted(line), None, "{line}");
        }
    }

    #[test]
    fn only_allowed_numbers_are_read_exactly() {
        for text in ["", "a", "NaN", "inf", "-inf", "1e999", "-1", "5.1"] {
            let (mut number, mut outline) = (2.0, Arc::from([[1.0, 2.0]]));
            assert!(!Value::Number(&mut number, 0.0..=5.0).read_exactly(text));
            let points = format!("0 0, 1 {text}");
            assert!(!Value::Outline(&mut outline, 0.0..=5.0).read_exactly(&points));
            assert_eq!((number, &*outline), (2.0, &[[1.0, 2.0]][..]), "{text}");
            let mut whole = 2;
            assert!(!Value::Whole(&mut whole, 1..=5).read_exactly(text));
            assert_eq!(whole, 2);
        }
    }
}
