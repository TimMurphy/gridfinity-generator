//! The controls for the label tab on a bin.

use eframe::egui;
use gridfinity::{
    BinOptions, Font, LabelTab, SHALLOWEST_TEXT, Side, TabPosition, TabText, TextFit, TextStyle,
    deepest_text, text_fit,
};

use crate::fonts::Fonts;
use crate::widgets::{choices, colour_button, field, is_sidebar, toggles, wide_field};

/// The largest text offered, in millimetres. It is about as much as fits.
const MAX_SIZE: f64 = 12.0;

/// The family's place in the list, and whether it is bold and italic.
type FontKey = (usize, bool, bool);

pub struct LabelForm {
    pub tab: bool,
    side: Side,
    position: TabPosition,
    text: String,
    pub fonts: Fonts,
    /// Which font in the list is chosen.
    family: Option<usize>,
    bold: bool,
    italic: bool,
    underlined: bool,
    /// The font last read.
    font: Option<(FontKey, Result<Font, String>)>,
    /// Typed to shorten the list of fonts.
    search: String,
    size: f64,
    style: TextStyle,
    /// How far the text stands out or goes in, as chosen. This can be more than the
    /// tab allows.
    depth: f64,
    /// How the text came out for the last bin asked about.
    fit: Option<(BinOptions, TextFit)>,
}

impl Default for LabelForm {
    fn default() -> Self {
        Self {
            tab: false,
            side: Side::Back,
            position: TabPosition::Recessed,
            text: String::new(),
            fonts: Fonts::default(),
            family: None,
            bold: false,
            italic: false,
            underlined: false,
            font: None,
            search: String::new(),
            size: 5.0,
            style: TextStyle::Raised,
            depth: 0.6,
            fit: None,
        }
    }
}

impl LabelForm {
    /// The chosen tab, or `None` if there is none.
    pub fn label_tab(&self, stacking_lip: bool) -> Option<LabelTab> {
        let text = match &self.font {
            Some((_, Ok(font))) => Some(TabText {
                text: self.text.trim().to_owned(),
                font: font.clone(),
                size: self.size,
                underlined: self.underlined,
                style: self.style,
                depth: self.depth.min(self.deepest(stacking_lip)),
            }),
            _ => None,
        };
        self.tab.then_some(LabelTab {
            side: self.side,
            position: self.position,
            text: text.filter(|text| !text.text.is_empty()),
        })
    }

    /// The most that the text can stand out or go in.
    fn deepest(&self, stacking_lip: bool) -> f64 {
        deepest_text(self.position, self.style, stacking_lip)
    }

    /// Shows the controls for a tab that has been turned on.
    pub fn show(&mut self, ui: &mut egui::Ui, colour: &mut [u8; 3], stacking_lip: bool) {
        field(ui, "Side", |ui| {
            egui::ComboBox::from_id_salt("side")
                .width(60.0)
                .selected_text(side_name(self.side))
                .show_ui(ui, |ui| {
                    for side in Side::ALL {
                        ui.selectable_value(&mut self.side, side, side_name(side));
                    }
                })
                .response
        });
        field(ui, "Position", |ui| {
            egui::ComboBox::from_id_salt("position")
                .width(120.0)
                .selected_text(position_name(self.position))
                .show_ui(ui, |ui| {
                    for position in TabPosition::ALL {
                        let name = position_name(position);
                        ui.selectable_value(&mut self.position, position, name);
                    }
                })
                .response
        })
        .on_hover_text(position_help(self.position));
        let width = if is_sidebar(ui) { 290.0 } else { 160.0 };
        wide_field(ui, "Text", |ui| {
            let edit = egui::TextEdit::singleline(&mut self.text)
                .char_limit(100)
                .align(egui::Align2::LEFT_CENTER)
                .desired_width(width);
            ui.add(edit)
        });

        self.font_box(ui);
        toggles(
            ui,
            &mut [
                (&mut self.bold, "Bold"),
                (&mut self.italic, "Italic"),
                (&mut self.underlined, "Underline"),
            ],
        );
        let text_styles = [
            (TextStyle::Raised, "Raised", ""),
            (TextStyle::Engraved, "Engraved", ""),
        ];
        choices(ui, &mut self.style, &text_styles);
        field(ui, "Size", |ui| {
            let size = egui::DragValue::new(&mut self.size)
                .range(1.0..=MAX_SIZE)
                .speed(0.05)
                .max_decimals(1)
                .suffix(" mm");
            ui.add(size)
        })
        .on_hover_text("Height of capital letters");

        let name = match self.style {
            TextStyle::Raised => "Text height",
            TextStyle::Engraved => "Text depth",
        };
        let deepest = self.deepest(stacking_lip);
        let mut depth = self.depth.min(deepest);
        let response = field(ui, name, |ui| {
            let depth = egui::DragValue::new(&mut depth)
                .range(SHALLOWEST_TEXT..=deepest)
                .speed(0.01)
                .max_decimals(2)
                .suffix(" mm");
            ui.add(depth)
        });
        // Another style or position must not lose the choice.
        if response.changed() {
            self.depth = depth;
        }
        response.on_hover_text(format!("Up to {deepest} mm"));
        colour_button(ui, "Text colour", colour);
        self.load_font();
    }

    /// Says what to know about the tab on this bin.
    pub fn show_notes(&mut self, ui: &mut egui::Ui, bin: &BinOptions) {
        if bin.stacking_lip && self.position != TabPosition::Recessed {
            ui.label("Bins cannot stack on this tab. For that, use Recessed.");
        }
        if let Some((_, Err(message))) = &self.font {
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
        self.show_fit(ui, bin);
    }

    fn font_box(&mut self, ui: &mut egui::Ui) {
        let Some(list) = self.fonts.get(ui.ctx()) else {
            wide_field(ui, "Font", |ui| ui.label("Finding fonts…"));
            return;
        };
        let chosen = self.family.get_or_insert(list.default);
        let width = if is_sidebar(ui) { 290.0 } else { 160.0 };
        wide_field(ui, "Font", |ui| {
            egui::ComboBox::from_id_salt("font")
                .width(width)
                .selected_text(&list.families[*chosen].name)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show_ui(ui, |ui| {
                    let hint =
                        egui::TextEdit::singleline(&mut self.search).hint_text("Search fonts");
                    ui.add(hint);
                    let search = self.search.to_lowercase();
                    let found: Vec<_> = (0..list.families.len())
                        .filter(|&i| list.families[i].name.to_lowercase().contains(&search))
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
                                if ui.selectable_label(i == *chosen, name).clicked() {
                                    *chosen = i;
                                    self.search.clear();
                                    ui.close();
                                }
                            }
                        },
                    );
                })
                .response
        });
    }

    /// Reads the chosen font if it is not the last one read.
    fn load_font(&mut self) {
        let (Fonts::Ready(list), Some(family)) = (&self.fonts, self.family) else {
            return;
        };
        let wanted = (family, self.bold, self.italic);
        if self.font.as_ref().is_none_or(|(last, _)| *last != wanted) {
            let font = list.families[family].load(self.bold, self.italic);
            self.font = Some((wanted, font));
        }
    }

    /// Says so if the text on this bin is not as asked for.
    fn show_fit(&mut self, ui: &mut egui::Ui, bin: &BinOptions) {
        let Some(text) = bin.label_tab.as_ref().and_then(|tab| tab.text.as_ref()) else {
            return;
        };
        if self.fit.as_ref().is_none_or(|(last, _)| last != bin) {
            self.fit = Some((bin.clone(), text_fit(bin)));
        }
        let Some((_, fit)) = &self.fit else { return };
        if let Some(size) = fit.size
            && size < text.size
        {
            ui.label(format!("Text made smaller to fit: {size:.1} mm"));
        }
        if !fit.missing.is_empty() {
            let missing: String = fit.missing.iter().collect();
            let message = format!("Not in this font, so left out: {missing}");
            ui.colored_label(ui.visuals().error_fg_color, message);
        }
    }
}

#[cfg(test)]
impl LabelForm {
    /// Turns on the tab with a position that has a warning.
    pub fn show_all_for_test(&mut self) {
        self.tab = true;
        self.position = TabPosition::TopAligned;
    }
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
