use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, Filling, Magnet, Mesh,
    ShadowBoxOptions, Split, baseplate, hollow_bin, hollow_bin_parts, shadow_box, split_baseplate,
};

/// The longest text to put in a file name.
const LONGEST_NAME: usize = 40;

/// Millimetres to the nearest hundredth.
pub fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Something the app can show and save.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Bin(BinOptions),
    /// Cut into pieces if there is a split.
    Baseplate(BaseplateOptions, Option<Split>),
    ShadowBox(ShadowBoxOptions),
}

/// The meshes to print in different colours.
pub struct Pieces {
    pub body: Mesh,
    pub text: Option<Mesh>,
}

impl Pieces {
    /// Roughly how a slicer fills them.
    pub fn filling(&self) -> Filling {
        let body = Filling::new(&self.body);
        let text = self.text.as_ref().map(Filling::new).unwrap_or_default();
        Filling {
            shell: body.shell + text.shell,
            inside: body.inside + text.inside,
        }
    }
}

/// Red, green and blue of each piece.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Colours {
    pub body: [u8; 3],
    pub text: [u8; 3],
}

impl Default for Colours {
    fn default() -> Self {
        Self {
            body: [255; 3],
            text: [0; 3],
        }
    }
}

/// The code for a colour, such as `#FF8000`.
pub fn colour_code([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

/// Reads a code such as `#FF8000`, in capitals or not. The `#` can be left out.
pub fn read_colour(code: &str) -> Option<[u8; 3]> {
    let code = code.trim();
    let digits = code.strip_prefix('#').unwrap_or(code);
    if digits.len() != 6 || digits.starts_with('+') {
        return None;
    }
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

impl Part {
    /// Outside length, width and height in millimetres.
    pub fn outside_size(&self) -> [f64; 3] {
        match self {
            Self::Bin(options) => options.outside_size(),
            Self::Baseplate(options, _) => options.outside_size(),
            Self::ShadowBox(options) => options.outside_size(),
        }
    }

    /// Like [`Self::outside_size`], but with the gaps between any pieces.
    pub fn preview_size(&self) -> [f64; 3] {
        match self {
            Self::Baseplate(options, Some(split)) => split.outside_size(options),
            _ => self.outside_size(),
        }
    }

    /// The same part without its label or items.
    pub fn without_details(&self) -> Self {
        match self {
            Self::Bin(options) => Self::Bin(BinOptions {
                label_tab: None,
                ..options.clone()
            }),
            Self::Baseplate(options, split) => Self::Baseplate(*options, split.clone()),
            Self::ShadowBox(options) => Self::ShadowBox(ShadowBoxOptions {
                items: Vec::new(),
                clearance: 0.0,
                ..*options
            }),
        }
    }

    /// The whole part as one mesh, for formats that only hold one.
    pub fn mesh(&self) -> Mesh {
        match self {
            Self::Bin(options) => hollow_bin(options),
            Self::Baseplate(options, None) => baseplate(options),
            Self::Baseplate(..) => {
                let pieces = self.baseplate_pieces().into_iter().map(|(_, mesh)| mesh);
                Mesh::joined(&pieces.collect::<Vec<_>>())
            }
            Self::ShadowBox(options) => shadow_box(options),
        }
    }

    /// The pieces that a baseplate is cut into, with their names, as they go on the
    /// print bed. There are none if it is whole.
    pub fn baseplate_pieces(&self) -> Vec<(String, Mesh)> {
        let Self::Baseplate(options, Some(split)) = self else {
            return Vec::new();
        };
        let columns = split.columns.len();
        let meshes = split_baseplate(options, split).into_iter().enumerate();
        let pieces = meshes.map(|(i, mut mesh)| {
            if split.turned {
                mesh.turn();
            }
            let (row, column) = (i / columns + 1, i % columns + 1);
            (format!("Baseplate, row {row}, column {column}"), mesh)
        });
        pieces.collect()
    }

    /// What the preview shows. A baseplate that is cut is never turned here.
    pub fn pieces(&self) -> Pieces {
        match self {
            Self::Bin(options) => {
                let parts = hollow_bin_parts(options);
                Pieces {
                    body: parts.bin,
                    text: parts.text,
                }
            }
            Self::Baseplate(options, Some(split)) => Pieces {
                body: Mesh::joined(&split_baseplate(options, split)),
                text: None,
            },
            Self::Baseplate(..) | Self::ShadowBox(_) => Pieces {
                body: self.mesh(),
                text: None,
            },
        }
    }

    /// What to call the body in a file.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bin(_) => "Bin",
            Self::Baseplate(..) => "Baseplate",
            Self::ShadowBox(_) => "Shadow box",
        }
    }

    /// A name for its file, without an extension.
    pub fn file_stem(&self) -> String {
        match self {
            Self::Bin(options) => {
                let BinUnits {
                    length,
                    width,
                    height,
                } = options.units;
                let lip = if options.stacking_lip { "" } else { "-no-lip" };
                let scoop = if options.scoop.is_some() {
                    "-scoop"
                } else {
                    ""
                };
                let mut stem = format!(
                    "bin-{length}x{width}x{height}{lip}{scoop}{}",
                    magnets(options.magnet)
                );
                if let Some(tab) = &options.label_tab {
                    let text = tab.text.as_ref().map(|text| for_file_name(&text.text));
                    let text = text.filter(|text| !text.is_empty());
                    stem.push('-');
                    stem.push_str(text.as_deref().unwrap_or("tab"));
                }
                stem
            }
            Self::ShadowBox(options) => {
                let BinUnits {
                    length,
                    width,
                    height,
                } = options.units;
                let lip = if options.stacking_lip { "" } else { "-no-lip" };
                let magnets = magnets(options.magnet);
                format!("shadow-box-{length}x{width}x{height}{lip}{magnets}")
            }
            Self::Baseplate(options, split) => {
                let BaseplateUnits { length, width } = options.units;
                let magnets = magnets(options.magnet);
                let screws = if options.screw.is_some() {
                    "-screws"
                } else {
                    ""
                };
                // The size of the drawer it fits, as the units do not say.
                let outside = if options.edging == Edging::NONE {
                    String::new()
                } else {
                    let [length, width, _] = options.outside_size().map(hundredths);
                    format!("-{length}x{width}mm")
                };
                let pieces = split.as_ref().map(Split::count);
                let pieces = pieces.map_or(String::new(), |count| format!("-{count}-pieces"));
                format!("baseplate-{length}x{width}{outside}{magnets}{screws}{pieces}")
            }
        }
    }
}

/// What magnet holes add to a file name.
fn magnets(magnet: Option<Magnet>) -> &'static str {
    if magnet.is_some() { "-magnets" } else { "" }
}

/// The words of some text, joined by hyphens.
fn for_file_name(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    let short: String = words.join("-").chars().take(LONGEST_NAME).collect();
    short.trim_end_matches('-').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_use_only_letters_and_digits() {
        assert_eq!(for_file_name(" M3 × 10/12 \"Écrous\"… "), "M3-10-12-Écrous");
        assert_eq!(for_file_name("../.."), "");
        assert_eq!(for_file_name(&"ab ".repeat(50)).chars().count(), 38 + 2);
    }

    #[test]
    fn the_pieces_of_a_baseplate_say_where_they_belong() {
        let options = BaseplateOptions {
            units: BaseplateUnits {
                length: 3,
                width: 2,
            },
            edging: Edging::NONE,
            magnet: None,
            screw: None,
        };
        let whole = Part::Baseplate(options, None);
        assert!(whole.baseplate_pieces().is_empty());
        for turned in [false, true] {
            let split = Split {
                columns: vec![2, 1],
                rows: vec![1, 1],
                turned,
            };
            let part = Part::Baseplate(options, Some(split));
            let pieces = part.baseplate_pieces();
            let names = pieces.iter().map(|(name, _)| name.as_str());
            let expected = [
                "Baseplate, row 1, column 1",
                "Baseplate, row 1, column 2",
                "Baseplate, row 2, column 1",
                "Baseplate, row 2, column 2",
            ];
            assert_eq!(names.collect::<Vec<_>>(), expected);

            // Only files have them turned. There is 10 mm between the pieces.
            let size = |mesh: &Mesh| {
                [0, 1].map(|i| {
                    let values = mesh.vertices.iter().map(|v| v[i]);
                    let highest = values.clone().fold(f64::MIN, f64::max);
                    (highest - values.fold(f64::MAX, f64::min)).round()
                })
            };
            let turn = |[x, y]: [f64; 2]| if turned { [y, x] } else { [x, y] };
            assert_eq!(size(&pieces[0].1), turn([84.0, 42.0]));
            assert_eq!(size(&part.mesh()), turn([136.0, 94.0]));
            assert_eq!(size(&part.pieces().body), [136.0, 94.0]);
            assert_eq!(part.preview_size(), [136.0, 94.0, 5.0]);
            assert_eq!(part.outside_size(), [126.0, 84.0, 5.0]);
        }
    }

    #[test]
    fn colours_have_codes() {
        assert_eq!(colour_code([255, 128, 0]), "#FF8000");
        for code in ["#FF8000", "#ff8000", "FF8000", " #FF8000\n"] {
            assert_eq!(read_colour(code), Some([255, 128, 0]), "{code}");
        }
        for wrong in [
            "", "#", "#FF800", "#FF80000", "#+F8000", "#GG8000", "##FF800", "#é8000",
        ] {
            assert_eq!(read_colour(wrong), None, "{wrong}");
        }
    }
}
