use gridfinity::{
    BaseplateOptions, BaseplateUnits, BinOptions, BinUnits, Edging, Filling, Magnet, Mesh,
    ShadowBoxOptions, Split, baseplate, hollow_bin, hollow_bin_parts, shadow_box, split_baseplate,
    split_bin,
};

/// The longest text to put in a file name.
const LONGEST_NAME: usize = 40;

/// Millimetres to the nearest hundredth.
pub fn hundredths(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Something the app can show and save. It is cut into pieces if there is a split.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Bin(BinOptions, Option<Split>),
    Baseplate(BaseplateOptions, Option<Split>),
    ShadowBox(ShadowBoxOptions, Option<Split>),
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
            Self::Bin(options, _) => options.outside_size(),
            Self::Baseplate(options, _) => options.outside_size(),
            Self::ShadowBox(options, _) => options.outside_size(),
        }
    }

    /// Like [`Self::outside_size`], but with the gaps between any pieces.
    pub fn preview_size(&self) -> [f64; 3] {
        let whole = self.outside_size();
        self.split()
            .map_or(whole, |split| split.outside_size(whole))
    }

    /// Where it is cut, if it is.
    pub fn split(&self) -> Option<&Split> {
        match self {
            Self::Bin(_, split) | Self::Baseplate(_, split) | Self::ShadowBox(_, split) => {
                split.as_ref()
            }
        }
    }

    /// The same part without its label or items.
    pub fn without_details(&self) -> Self {
        match self {
            Self::Bin(options, split) => {
                let options = BinOptions {
                    label_tab: None,
                    ..options.clone()
                };
                Self::Bin(options, split.clone())
            }
            Self::Baseplate(options, split) => Self::Baseplate(*options, split.clone()),
            Self::ShadowBox(options, split) => {
                let options = ShadowBoxOptions {
                    items: Vec::new(),
                    clearance: 0.0,
                    ..*options
                };
                Self::ShadowBox(options, split.clone())
            }
        }
    }

    /// The whole part as one mesh, for formats that only hold one. Any pieces are apart,
    /// as they go on the print bed.
    pub fn mesh(&self) -> Mesh {
        // Raised text is one with the bin here.
        let whole = || match self {
            Self::Bin(options, _) => hollow_bin(options),
            Self::Baseplate(options, _) => baseplate(options),
            Self::ShadowBox(options, _) => shadow_box(options),
        };
        let Some(split) = self.split() else {
            return whole();
        };
        let mut mesh = Mesh::joined(&match self {
            Self::Baseplate(options, _) => split_baseplate(options, split),
            Self::Bin(..) | Self::ShadowBox(..) => split_bin(&whole(), split),
        });
        if split.turned {
            mesh.turn();
        }
        mesh
    }

    /// What goes in a file that can hold several objects, with a name for each: the
    /// whole part, or the pieces that it is cut into as they go on the print bed.
    pub fn objects(&self) -> Vec<(String, Pieces)> {
        let Some(split) = self.split() else {
            return vec![(self.name().to_owned(), self.whole())];
        };
        let columns = split.columns.len();
        let objects = self.cut(split).into_iter().enumerate();
        let objects = objects.map(|(i, mut piece)| {
            if split.turned {
                piece.body.turn();
                piece.text.iter_mut().for_each(Mesh::turn);
            }
            let (row, column) = (i / columns + 1, i % columns + 1);
            let name = format!("{}, row {row}, column {column}", self.name());
            (name, piece)
        });
        objects.collect()
    }

    /// What the preview shows. A part that is cut is never turned here.
    pub fn pieces(&self) -> Pieces {
        let Some(split) = self.split() else {
            return self.whole();
        };
        let (bodies, texts): (Vec<_>, Vec<_>) = self
            .cut(split)
            .into_iter()
            .map(|piece| (piece.body, piece.text))
            .unzip();
        let texts: Vec<_> = texts.into_iter().flatten().collect();
        Pieces {
            body: Mesh::joined(&bodies),
            text: (!texts.is_empty()).then(|| Mesh::joined(&texts)),
        }
    }

    /// The part before it is cut.
    fn whole(&self) -> Pieces {
        let body = match self {
            Self::Bin(options, _) => {
                let parts = hollow_bin_parts(options);
                return Pieces {
                    body: parts.bin,
                    text: parts.text,
                };
            }
            Self::Baseplate(options, _) => baseplate(options),
            Self::ShadowBox(options, _) => shadow_box(options),
        };
        Pieces { body, text: None }
    }

    /// The pieces, row by row and not turned. Text is only on some of them.
    fn cut(&self, split: &Split) -> Vec<Pieces> {
        // Baseplates are built in pieces, with square corners at the cuts.
        if let Self::Baseplate(options, _) = self {
            let bodies = split_baseplate(options, split).into_iter();
            return bodies.map(|body| Pieces { body, text: None }).collect();
        }
        let whole = self.whole();
        let mut texts = whole.text.map(|text| split_bin(&text, split).into_iter());
        let bodies = split_bin(&whole.body, split).into_iter();
        bodies
            .map(|body| {
                let text = texts.as_mut().and_then(Iterator::next);
                let text = text.filter(|text| !text.triangles.is_empty());
                Pieces { body, text }
            })
            .collect()
    }

    /// What to call the body in a file.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bin(..) => "Bin",
            Self::Baseplate(..) => "Baseplate",
            Self::ShadowBox(..) => "Shadow box",
        }
    }

    /// A name for its file, without an extension.
    pub fn file_stem(&self) -> String {
        let stem = match self {
            Self::Bin(options, _) => {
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
            Self::ShadowBox(options, _) => {
                let BinUnits {
                    length,
                    width,
                    height,
                } = options.units;
                let lip = if options.stacking_lip { "" } else { "-no-lip" };
                let magnets = magnets(options.magnet);
                format!("shadow-box-{length}x{width}x{height}{lip}{magnets}")
            }
            Self::Baseplate(options, _) => {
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
                format!("baseplate-{length}x{width}{outside}{magnets}{screws}")
            }
        };
        match self.split() {
            Some(split) => format!("{stem}-{}-pieces", split.count()),
            None => stem,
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
    use gridfinity::{Font, LabelTab, Side, TabPosition, TabText, TextStyle};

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
        assert!(whole.split().is_none());
        for turned in [false, true] {
            let split = Split {
                columns: vec![2, 1],
                rows: vec![1, 1],
                turned,
            };
            let part = Part::Baseplate(options, Some(split));
            let pieces = part.objects();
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
            assert_eq!(size(&pieces[0].1.body), turn([84.0, 42.0]));
            assert_eq!(size(&part.mesh()), turn([136.0, 94.0]));
            assert_eq!(size(&part.pieces().body), [136.0, 94.0]);
            assert_eq!(part.preview_size(), [136.0, 94.0, 5.0]);
            assert_eq!(part.outside_size(), [126.0, 84.0, 5.0]);
        }
    }

    #[test]
    fn a_bin_is_cut_with_its_label() {
        let fonts = eframe::egui::FontDefinitions::default().font_data;
        let font = Font::new((*fonts["Ubuntu-Light"].font).as_ref().to_vec(), 0).unwrap();
        for style in [TextStyle::Raised, TextStyle::Engraved] {
            let options = BinOptions {
                units: BinUnits {
                    length: 3,
                    width: 2,
                    height: 3,
                },
                stacking_lip: true,
                label_tab: Some(LabelTab {
                    side: Side::Back,
                    position: TabPosition::Recessed,
                    text: Some(TabText {
                        text: "M3".to_owned(),
                        font: font.clone(),
                        size: 5.0,
                        underlined: false,
                        style,
                        depth: 0.6,
                    }),
                }),
                scoop: None,
                magnet: None,
            };
            let split = Split {
                columns: vec![1, 1, 1],
                rows: vec![1, 1],
                turned: true,
            };
            let part = Part::Bin(options.clone(), Some(split));
            assert_eq!(part.file_stem(), "bin-3x2x3-M3-6-pieces");
            let objects = part.objects();
            // The text is short enough for the piece in the middle.
            let with_text: Vec<_> = objects
                .iter()
                .filter(|(_, piece)| piece.text.is_some())
                .map(|(name, _)| name.as_str())
                .collect();
            assert_eq!(with_text, ["Bin, row 2, column 2"]);
            assert_eq!(objects.len(), 6);
            assert!(part.pieces().text.is_some());

            // Formats with one mesh have the text on the bin as well.
            let bounds = |meshes: &[&Mesh]| {
                [0, 1, 2].map(|i| {
                    let values = meshes.iter().flat_map(|m| &m.vertices).map(|v| v[i]);
                    let highest = values.clone().fold(f64::MIN, f64::max);
                    highest - values.fold(f64::MAX, f64::min)
                })
            };
            let bodies: Vec<_> = objects.iter().map(|(_, piece)| &piece.body).collect();
            let [length, width, _] = options.outside_size();
            for size in [bounds(&bodies), bounds(&[&part.mesh()])] {
                assert!((size[0] - (width + 10.0)).abs() < 1e-3, "{size:?}");
                assert!((size[1] - (length + 20.0)).abs() < 1e-3, "{size:?}");
            }
        }
    }

    #[test]
    fn a_shadow_box_says_what_its_pieces_are() {
        let options = ShadowBoxOptions {
            units: BinUnits {
                length: 2,
                width: 1,
                height: 3,
            },
            stacking_lip: false,
            magnet: None,
            clearance: 0.5,
            items: Vec::new(),
        };
        let split = Split {
            columns: vec![1, 1],
            rows: vec![1],
            turned: false,
        };
        let part = Part::ShadowBox(options, Some(split));
        assert_eq!(part.file_stem(), "shadow-box-2x1x3-no-lip-2-pieces");
        let names: Vec<_> = part.objects().into_iter().map(|(name, _)| name).collect();
        assert_eq!(
            names,
            ["Shadow box, row 1, column 1", "Shadow box, row 1, column 2"]
        );
        assert_eq!(part.preview_size(), [93.5, 41.5, 21.0]);
        assert_eq!(part.outside_size(), [83.5, 41.5, 21.0]);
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
