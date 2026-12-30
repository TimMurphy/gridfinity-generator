//! The controls for the label tab on a bin.

use std::ops::RangeInclusive;

use eframe::egui;
use gridfinity::{
    BinOptions, Font, LabelTab, SHALLOWEST_TEXT, Side, TabPosition, TabText, TextFit, TextStyle,
    deepest_text, text_fit,
};

use crate::fonts::Fonts;
use crate::widgets::{choices, colour_box, field, is_sidebar, number_box, toggles, wide_field};

/// The sizes of text offered, in millimetres. The largest is about as much as fits.
pub const TEXT_SIZES: RangeInclusive<f64> = 1.0..=12.0;
/// The most characters on a label.
pub const LONGEST_TEXT: usize = 100;

/// The family's place in the list, and whether it is bold and italic.
type FontKey = (usize, bool, bool);

/// Everything to choose about a label.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelChoices {
    pub side: Side,
    pub position: TabPosition,
    pub text: String,
    /// The name of a font family, or nothing for the system's sans-serif font.
    pub font: String,
    pub bold: bool,
    pub italic: bool,
    pub underlined: bool,
    pub size: f64,
    pub style: TextStyle,
    /// How far the text stands out or goes in. This can be more than the tab allows.
    pub depth: f64,
}

impl Default for LabelChoices {
    fn default() -> Self {
        Self {
            side: Side::Back,
            position: TabPosition::Recessed,
            text: String::new(),
            font: String::new(),
            bold: false,
            italic: false,
            underlined: false,
            size: 5.0,
            style: TextStyle::Raised,
            depth: 0.6,
        }
    }
}

#[derive(Default)]
pub struct LabelForm {
    pub tab: bool,
    pub choices: LabelChoices,
    pub fonts: Fonts,
    /// The font last read.
    font: Option<(FontKey, Result<Font, String>)>,
    /// Typed to shorten the list of fonts.
    search: String,
    /// How the text came out for the last bin asked about.
    fit: Option<(BinOptions, TextFit)>,
}

impl LabelForm {
    /// The chosen tab, or `None` if there is none.
    pub fn label_tab(&self, stacking_lip: bool) -> Option<LabelTab> {
        let choices = &self.choices;
        let text = match &self.font {
            Some((_, Ok(font))) => Some(TabText {
                text: choices.text.trim().to_owned(),
                font: font.clone(),
                size: choices.size,
                underlined: choices.underlined,
                style: choices.style,
                depth: choices.depth.min(self.deepest(stacking_lip)),
            }),
            _ => None,
        };
        self.tab.then_some(LabelTab {
            side: choices.side,
            position: choices.position,
            text: text.filter(|text| !text.text.is_empty()),
        })
    }

    /// Whether there is text that cannot be shown yet.
    pub fn is_waiting_for_font(&self) -> bool {
        self.tab && self.font.is_none() && !self.choices.text.trim().is_empty()
    }

    /// The most that the text can stand out or go in.
    fn deepest(&self, stacking_lip: bool) -> f64 {
        deepest_text(self.choices.position, self.choices.style, stacking_lip)
    }

    /// Shows the controls for a tab that has been turned on.
    pub fn show(&mut self, ui: &mut egui::Ui, colour: &mut [u8; 3], stacking_lip: bool) {
        let deepest = self.deepest(stacking_lip);
        let choices = &mut self.choices;
        side_box(ui, &mut choices.side);
        position_box(ui, &mut choices.position);
        text_box(ui, &mut choices.text);
        font_box(
            ui,
            &mut self.fonts,
            &mut choices.font,
            &mut self.search,
            false,
        );
        style_buttons(ui, choices);
        size_box(ui, &mut choices.size);
        let name = match choices.style {
            TextStyle::Raised => "Text height",
            TextStyle::Engraved => "Text depth",
        };
        depth_box(ui, name, &mut choices.depth, deepest)
            .on_hover_text(format!("Up to {deepest} mm"));
        wide_field(ui, "Text colour", |ui| {
            colour_box(ui, "text colour", colour)
        });
        self.load_font();
    }

    /// Says what to know about the tab on this bin.
    pub fn show_notes(&mut self, ui: &mut egui::Ui, bin: &BinOptions) {
        if bin.stacking_lip && self.choices.position != TabPosition::Recessed {
            ui.label("Bins cannot stack on this tab. For that, use Recessed.");
        }
        let wanted = &self.choices.font;
        if let Fonts::Ready(list) = &self.fonts
            && !(wanted.is_empty() || self.choices.text.trim().is_empty())
            && list.find(wanted).is_none()
        {
            let used = &list.families[list.default].name;
            ui.label(format!(
                "{wanted} is not installed, so the text is in {used} instead."
            ));
        }
        if let Some((_, Err(message))) = &self.font {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        if let Some(fit) = self.fit(bin)
            && !fit.missing.is_empty()
        {
            let missing: String = fit.missing.iter().collect();
            let message = format!("Not in this font, so left out: {missing}");
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }

    /// Reads the chosen font if it is not the last one read.
    fn load_font(&mut self) {
        let Fonts::Ready(list) = &self.fonts else {
            return;
        };
        let family = list.find(&self.choices.font).unwrap_or(list.default);
        let (bold, italic) = (self.choices.bold, self.choices.italic);
        let wanted = (family, bold, italic);
        if self.font.as_ref().is_none_or(|(last, _)| *last != wanted) {
            let font = list.families[family].load(bold, italic);
            self.font = Some((wanted, font));
        }
    }

    /// Says so if the text on this bin is smaller than asked for.
    pub fn show_size_used(&mut self, ui: &mut egui::Ui, bin: &BinOptions) {
        let wanted = self.choices.size;
        if let Some(size) = self.fit(bin).and_then(|fit| fit.size)
            && size < wanted
        {
            ui.label(format!("Text made smaller to fit: {size:.1} mm"));
        }
    }

    /// How the text comes out on this bin, or `None` if it has no text.
    fn fit(&mut self, bin: &BinOptions) -> Option<&TextFit> {
        bin.label_tab.as_ref()?.text.as_ref()?;
        if self.fit.as_ref().is_none_or(|(last, _)| last != bin) {
            self.fit = Some((bin.clone(), text_fit(bin)));
        }
        self.fit.as_ref().map(|(_, fit)| fit)
    }
}

#[cfg(test)]
impl LabelForm {
    /// Turns on the tab with a position that has a warning.
    pub fn show_all_for_test(&mut self) {
        self.tab = true;
        self.choices.position = TabPosition::TopAligned;
    }
}

pub fn side_box(ui: &mut egui::Ui, side: &mut Side) {
    field(ui, "Side", |ui| {
        egui::ComboBox::from_id_salt("side")
            .width(60.0)
            .selected_text(side_name(*side))
            .show_ui(ui, |ui| {
                for option in Side::ALL {
                    ui.selectable_value(side, option, side_name(option));
                }
            })
            .response
    });
}

pub fn position_box(ui: &mut egui::Ui, position: &mut TabPosition) {
    field(ui, "Position", |ui| {
        egui::ComboBox::from_id_salt("position")
            .width(120.0)
            .selected_text(position_name(*position))
            .show_ui(ui, |ui| {
                for option in TabPosition::ALL {
                    ui.selectable_value(position, option, position_name(option));
                }
            })
            .response
    })
    .on_hover_text(position_help(*position));
}

/// Width of the boxes that take up a row.
fn wide_width(ui: &egui::Ui) -> f32 {
    if is_sidebar(ui) { 290.0 } else { 160.0 }
}

pub fn text_box(ui: &mut egui::Ui, text: &mut String) {
    let width = wide_width(ui);
    wide_field(ui, "Text", |ui| {
        let edit = egui::TextEdit::singleline(text)
            .char_limit(LONGEST_TEXT)
            .align(egui::Align2::LEFT_CENTER)
            .desired_width(width);
        ui.add(edit)
    });
}

/// A list of fonts. `font` is the name of a family, or nothing for the system's
/// font, which `offer_system` puts at the top of the list.
pub fn font_box(
    ui: &mut egui::Ui,
    fonts: &mut Fonts,
    font: &mut String,
    search: &mut String,
    offer_system: bool,
) {
    let Some(list) = fonts.get(ui.ctx()) else {
        wide_field(ui, "Font", |ui| ui.label("Finding fonts…"));
        return;
    };
    let system = &list.families[list.default].name;
    let found = list.find(font);
    let shown = match found {
        Some(i) => list.families[i].name.clone(),
        None if !offer_system => system.clone(),
        None if font.is_empty() => format!("System: {system}"),
        None => format!("{font} (not installed)"),
    };
    let chosen = found.or((!offer_system).then_some(list.default));
    let width = wide_width(ui);
    wide_field(ui, "Font", |ui| {
        egui::ComboBox::from_id_salt("font")
            .width(width)
            .truncate()
            .selected_text(shown)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.add(egui::TextEdit::singleline(search).hint_text("Search fonts"));
                let wanted = search.to_lowercase();
                if offer_system
                    && wanted.is_empty()
                    && ui
                        .selectable_label(font.is_empty(), format!("System: {system}"))
                        .clicked()
                {
                    font.clear();
                    ui.close();
                }
                let found: Vec<_> = (0..list.families.len())
                    .filter(|&i| list.families[i].name.to_lowercase().contains(&wanted))
                    .collect();
                let height = ui.spacing().interact_size.y;
                egui::ScrollArea::vertical().max_height(300.0).show_rows(
                    ui,
                    height,
                    found.len(),
                    |ui, rows| {
                        ui.set_min_width(260.0);
                        for &i in &found[rows] {
                            let name = &list.families[i].name;
                            if ui.selectable_label(Some(i) == chosen, name).clicked() {
                                font.clone_from(name);
                                search.clear();
                                ui.close();
                            }
                        }
                    },
                );
            })
            .response
    });
}

/// Bold, italic and underline, and raised or engraved.
pub fn style_buttons(ui: &mut egui::Ui, label: &mut LabelChoices) {
    toggles(
        ui,
        &mut [
            (&mut label.bold, "Bold"),
            (&mut label.italic, "Italic"),
            (&mut label.underlined, "Underline"),
        ],
    );
    let styles = [
        (TextStyle::Raised, "Raised", ""),
        (TextStyle::Engraved, "Engraved", ""),
    ];
    choices(ui, &mut label.style, &styles);
}

pub fn size_box(ui: &mut egui::Ui, size: &mut f64) {
    let number = number_box(size, 1)
        .range(TEXT_SIZES)
        .speed(0.05)
        .suffix(" mm");
    field(ui, "Size", |ui| ui.add(number)).on_hover_text("Height of capital letters");
}

/// How far text stands out or goes in. A choice that is more than `deepest` is kept
/// until it is changed, as another style or position must not lose it.
pub fn depth_box(ui: &mut egui::Ui, name: &str, chosen: &mut f64, deepest: f64) -> egui::Response {
    let mut depth = chosen.min(deepest);
    let number = number_box(&mut depth, 2)
        .range(SHALLOWEST_TEXT..=deepest)
        .speed(0.01)
        .suffix(" mm");
    let response = field(ui, name, |ui| ui.add(number));
    if response.changed() {
        *chosen = depth;
    }
    response
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Back => "Back",
        Side::Front => "Front",
        Side::Left => "Left",
        Side::Right => "Right",
    }
}

fn position_name(position: TabPosition) -> &'static str {
    match position {
        TabPosition::Recessed => "Recessed",
        TabPosition::TopAligned => "Top aligned",
        TabPosition::BottomAligned => "Bottom aligned",
    }
}

fn position_help(position: TabPosition) -> &'static str {
    match position {
        TabPosition::Recessed => "Below the top of the bin, so that bins can stack",
        TabPosition::TopAligned => "The tab's top is level with the top of the bin",
        TabPosition::BottomAligned => "The tab's bottom edge is level with the top of the bin",
    }
}
