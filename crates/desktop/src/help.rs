//! Short explanations of how to use the app, over the rest of the window.

use eframe::egui::{self, FontSelection, RichText, text::LayoutJob};

use crate::theme;
use crate::widgets::choices;

/// The most width that is easy to read.
const WIDTH: f32 = 600.0;
/// Space that every topic gets, so that the buttons stay in place.
const HEIGHT: f32 = 220.0;
/// The least space between the help and the edges of the window.
const MARGIN: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Topic {
    Basics,
    Parts,
    Photos,
    ShadowBoxes,
    Keys,
}

const TOPICS: [(Topic, &str, &str); 5] = [
    (Topic::Basics, "Basics", ""),
    (Topic::Parts, "Parts", ""),
    (Topic::Photos, "Photos", ""),
    (Topic::ShadowBoxes, "Shadow boxes", ""),
    (Topic::Keys, "Mouse and keys", ""),
];

impl Topic {
    /// What there is to say, as names and explanations.
    fn entries(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Basics => &[
                (
                    "1. Choose a part.",
                    "Hollow bins hold loose things, shadow boxes have a pocket for each of your tools, and both stand on a baseplate.",
                ),
                (
                    "2. Set the size in units.",
                    "Measure your drawer. A unit is 42 mm for length and width, and 7 mm for height.",
                ),
                (
                    "3. Switch on what you need.",
                    "The preview shows exactly what will be printed.",
                ),
                (
                    "4. Send it to your slicer, or save it.",
                    "Send to slicer uses the default app for 3MF files, which you can change in your system's settings. 3MF files keep colours and STL files do not.",
                ),
                (
                    "Hints:",
                    "point at a control to see more about it, if there is more to say.",
                ),
            ],
            Self::Parts => &[
                (
                    "Stacking lip:",
                    "a rim that holds another bin of the same length and width on top.",
                ),
                (
                    "Label tab:",
                    "a shelf for text along one side. The text is a separate part in 3MF files, so it can have its own colour. Bins only stack on a recessed tab.",
                ),
                (
                    "Scoop:",
                    "a curve opposite the label tab, for sliding small parts out.",
                ),
                (
                    "Magnet holes:",
                    "four in each grid square, in bins and baseplates. Type the size of the magnet, as the hole is made a little larger. Magnets need glue.",
                ),
                (
                    "Screw holes:",
                    "one in the middle of each square of a baseplate, for countersunk screws.",
                ),
            ],
            Self::Photos => &[
                (
                    "1. Lay your tools on white A4 or Letter paper.",
                    "Put the paper on a darker surface, and leave space round every tool and inside the edge of the paper.",
                ),
                (
                    "2. Take a photo from straight above.",
                    "All four edges of the paper have to be visible, as they set the scale. Even light without hard shadows works best. Do not zoom.",
                ),
                (
                    "3. Add items from photo.",
                    "Choose the right paper size. Photos can be JPEG, PNG or WebP, but not HEIC.",
                ),
                (
                    "4. Check the outlines.",
                    "Raise the sensitivity to find pale items, or lower it to lose shadows. Click an item to leave it out.",
                ),
                (
                    "If the paper is not found,",
                    "drag the four circles to its corners.",
                ),
            ],
            Self::ShadowBoxes => &[
                (
                    "Plan:",
                    "the box from above. Drag an item to move it, and drag its circle to turn it.",
                ),
                (
                    "Item length:",
                    "measure the item and type its length. Thick items look larger in photos, and this corrects the whole shape.",
                ),
                (
                    "Finger scoop:",
                    "space to get hold of the item. Drag the part beside the item to move it, its circle to turn it, and its squares to change its size.",
                ),
                (
                    "Clearance:",
                    "the space round every item. More makes a looser fit.",
                ),
                (
                    "Red items",
                    "do not fit in the box. Move them, or make the box larger.",
                ),
                (
                    "Items are not kept when the app closes,",
                    "so save the part first.",
                ),
            ],
            Self::Keys => &[
                (
                    "Preview:",
                    "drag to rotate, and scroll or pinch to zoom. Reset view goes back to the start.",
                ),
                (
                    "Number boxes:",
                    "drag sideways to change them, or click to type.",
                ),
                (
                    "Tab:",
                    "goes to the next control. Space or Enter presses it.",
                ),
                (
                    "Arrow keys:",
                    "go through the items in the plan of a shadow box, once Tab has reached it.",
                ),
                (
                    "Delete or Backspace:",
                    "deletes the selected item. Undo delete puts it back.",
                ),
                ("F1:", "opens and closes this help. Esc closes it too."),
            ],
        }
    }
}

/// The help that is open, if any.
#[derive(Default)]
pub struct Help(Option<Topic>);

impl Help {
    pub fn open(&mut self, topic: Topic) {
        self.0 = Some(topic);
    }

    /// Shows the help over everything else. `topic` is where F1 opens it.
    pub fn show(&mut self, ctx: &egui::Context, topic: Topic) {
        let was_open = self.0.is_some();
        if ctx.input(|i| i.events.iter().any(is_f1)) {
            self.0 = (!was_open).then_some(topic);
        }
        if !was_open && self.0.is_some() {
            // An open list would stay behind the help, and take the first Esc.
            egui::Popup::close_all(ctx);
        }
        let Some(topic) = &mut self.0 else { return };
        let modal = egui::Modal::new(egui::Id::unique("help"))
            .frame(theme::card().inner_margin(MARGIN))
            .backdrop_color(egui::Color32::from_black_alpha(180));
        let response = modal.show(ctx, |ui| {
            let space = ctx.content_rect().width() - 4.0 * MARGIN;
            ui.set_width(space.min(WIDTH));
            theme::make_roomy(ui);
            let is_closed = ui
                .horizontal(|ui| {
                    ui.label(RichText::new("Help").size(18.0));
                    let end = egui::Layout::right_to_left(egui::Align::Center);
                    ui.with_layout(end, |ui| ui.button("Close").clicked()).inner
                })
                .inner;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                choices(ui, topic, &TOPICS);
            });
            ui.add_space(6.0);
            ui.scope(|ui| {
                ui.set_min_height(HEIGHT);
                ui.spacing_mut().item_spacing.y = 9.0;
                for (name, text) in topic.entries() {
                    ui.label(entry(ui, name, text));
                }
            });
            is_closed
        });
        if response.inner || response.should_close() {
            self.0 = None;
        }
    }
}

/// Whether F1 went down. Holding it sends more events, which do not count.
fn is_f1(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key {
            key: egui::Key::F1,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
            ..
        }
    )
}

/// A name with its explanation after it, in one paragraph.
fn entry(ui: &egui::Ui, name: &str, text: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let name = RichText::new(format!("{name} ")).color(theme::TEXT);
    let text = RichText::new(text).color(theme::QUIET);
    for part in [name, text] {
        let align = egui::Align::Center;
        part.size(14.0)
            .append_to(&mut job, ui.style(), FontSelection::Default, align);
    }
    job
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::app::SMALLEST_WINDOW;

    #[test]
    fn every_topic_fits_in_the_smallest_window() {
        let mut harness = Harness::builder()
            .with_size(SMALLEST_WINDOW)
            .build_ui_state(
                |ui, help: &mut Help| {
                    theme::apply(ui.ctx());
                    help.show(ui.ctx(), Topic::Basics);
                },
                Help::default(),
            );
        for (topic, name, _) in TOPICS {
            harness.state_mut().open(topic);
            harness.run();
            let close = harness.get_by_label("Close").rect();
            assert!(close.top() >= 8.0, "{name} {close:?}");
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SMALLEST_WINDOW);
            for (part, _) in topic.entries() {
                let rect = harness.get_by_label_contains(part).rect();
                assert!(window.shrink(8.0).contains_rect(rect), "{part} {rect:?}");
            }
        }
    }
}
