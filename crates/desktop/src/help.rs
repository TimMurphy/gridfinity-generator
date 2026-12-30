//! Short explanations of how to use the app, over the rest of the window.

use eframe::egui::{self, FontSelection, RichText, text::LayoutJob};

use crate::theme;
use crate::widgets::{choices, dialog, dialog_page, is_pressed_once};

/// Space that every topic gets, so that the buttons stay in place.
const HEIGHT: f32 = 220.0;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
                    "Measure your drawer. Type the size, or use − and + to change it by one. A unit is 42 mm for length and width, and 7 mm for height.",
                ),
                (
                    "3. Switch on what you need.",
                    "The preview shows exactly what will be printed. The weight above it is a rough estimate, for the filament and infill in the settings.",
                ),
                (
                    "4. Send it to your slicer, or save it.",
                    "Send to slicer uses your system's default app for 3MF files. These keep colours, and STL files do not. Save a project as well, to change the part later.",
                ),
                (
                    "New versions:",
                    "the app only asks GitHub for them if you agree.",
                ),
                ("Hints:", "point at a control to see more about it."),
            ],
            Self::Parts => &[
                (
                    "Colour:",
                    "choose from the list, or type a code such as #FF8000.",
                ),
                (
                    "Stacking lip:",
                    "a rim that holds another bin of the same length and width on top.",
                ),
                (
                    "Label tab:",
                    "a shelf for text along one side, which has its own colour in 3MF files. Bins only stack on a recessed tab.",
                ),
                (
                    "Scoop:",
                    "a curve opposite the label tab, for sliding small parts out.",
                ),
                (
                    "Magnet holes:",
                    "four in each grid square, a little larger than the magnets, which need glue.",
                ),
                (
                    "Fit to drawer:",
                    "a baseplate with edging to fill a drawer.",
                ),
                (
                    "Screw holes:",
                    "one in the middle of each square of a baseplate, for countersunk screws.",
                ),
                (
                    "Split for print bed:",
                    "cuts a large part into pieces that fit on the bed in the settings. Glue those of bins and shadow boxes together.",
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
                    "Or drop a photo on the window, which does not work on Linux with Wayland. Choose the right paper size. Photos can be JPEG, PNG or WebP, but not HEIC.",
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
                    "To change the box later,",
                    "save it as a project, which keeps the items.",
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
                ("Delete or Backspace:", "deletes the selected item."),
                (
                    "Ctrl+Z:",
                    "undoes the last change to the part, and Ctrl+Shift+Z or Ctrl+Y redoes it.",
                ),
                (
                    "Ctrl+S:",
                    "does the same as Save STL. Ctrl+Shift+S saves a project, and Ctrl+O opens one. On a Mac, press Command instead of Ctrl.",
                ),
                (
                    "F1 and Ctrl+comma:",
                    "open the help and settings. Esc closes them.",
                ),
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

    pub fn is_open(&self) -> bool {
        self.0.is_some()
    }

    /// Shows the help over everything else. `topic` is where F1 opens it.
    pub fn show(&mut self, ctx: &egui::Context, topic: Topic) {
        let was_open = self.0.is_some();
        if is_pressed_once(ctx, egui::Modifiers::NONE, egui::Key::F1) {
            self.0 = (!was_open).then_some(topic);
        }
        if !was_open && self.0.is_some() {
            // An open list would stay behind the help, and take the first Esc.
            egui::Popup::close_all(ctx);
        }
        let Some(topic) = &mut self.0 else { return };
        let is_closed = dialog(ctx, "Help", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                choices(ui, topic, &TOPICS);
            });
            ui.add_space(6.0);
            dialog_page(ui, *topic, HEIGHT, 0.0, |ui| {
                ui.spacing_mut().item_spacing.y = 9.0;
                for (name, text) in topic.entries() {
                    ui.label(entry(ui, name, text));
                }
            });
        });
        if is_closed {
            self.0 = None;
        }
    }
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
            let role = egui::accesskit::Role::ScrollBar;
            assert!(harness.query_by_role(role).is_none(), "{name}");
            let close = harness.get_by_label("Close").rect();
            assert!(close.top() >= 8.0, "{name} {close:?}");
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, SMALLEST_WINDOW);
            for (part, _) in topic.entries() {
                let rect = harness.get_by_label_contains(part).rect();
                assert!(window.shrink(8.0).contains_rect(rect), "{part} {rect:?}");
            }
        }
    }

    #[test]
    fn a_topic_scrolls_when_it_does_not_fit() {
        // Smaller than the window can be, as after zooming in with Ctrl+plus.
        let mut harness = Harness::builder().with_size([480.0, 280.0]).build_ui_state(
            |ui, help: &mut Help| {
                theme::apply(ui.ctx());
                help.show(ui.ctx(), Topic::Basics);
            },
            Help::default(),
        );
        for (topic, name, _) in TOPICS {
            harness.state_mut().open(topic);
            harness.run();
            harness.run();
            let places = |harness: &Harness<'_, Help>| {
                ["Close", "Mouse and keys"].map(|name| harness.get_by_label(name).rect())
            };
            let before = places(&harness);
            assert!(before[0].top() >= 8.0, "{name} {before:?}");
            let role = egui::accesskit::Role::ScrollBar;
            let bar = harness.get_by_role(role).rect();
            assert!(bar.top() >= before[1].bottom(), "{name} {bar:?}");
            assert!(bar.bottom() <= 272.0, "{name} {bar:?}");
            let (last, _) = topic.entries().last().unwrap();
            let bottom =
                |harness: &Harness<'_, Help>| harness.get_by_label_contains(last).rect().bottom();
            assert!(bottom(&harness) > bar.bottom(), "{name}");
            let bar = bar.shrink(4.0);
            harness.drag_at(bar.center_top());
            harness.run();
            harness.hover_at(bar.center_bottom());
            harness.run();
            harness.drop_at(bar.center_bottom());
            harness.run();
            assert!(bottom(&harness) <= bar.bottom() + 4.0, "{name}");
            assert_eq!(places(&harness), before, "{name}");
        }
    }
}
