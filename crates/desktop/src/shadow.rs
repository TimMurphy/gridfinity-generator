//! The controls for a shadow box: a solid bin with pockets for items.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::thread;

use eframe::egui;
use gridfinity::{
    BinUnits, FINGER_SCOOP_WIDTH, FingerScoop, Item, Magnet, NARROWEST_FINGER_SCOOP,
    SHALLOWEST_POCKET, ShadowBoxOptions, Shape, deepest_pocket,
};

use crate::app::{MAX_UNITS, millimetres, millimetres_box};
use crate::dialog;
use crate::photo_import::{Choice, Loaded, PhotoImport, PhotoSettings, is_inside, load};
use crate::preview::RepaintOnDrop;
use crate::widgets::{field, half_row, section, switch};

/// The longest and widest finger scoops that the app offers.
const LONGEST_SCOOP: f64 = 500.0;
pub const WIDEST_SCOOP: f64 = 100.0;
/// The space round an item that the app offers.
pub const CLEARANCES: std::ops::RangeInclusive<f64> = 0.0..=5.0;

/// How items start.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NewItems {
    pub depth: f64,
    pub finger_scoop: bool,
    pub scoop_width: f64,
    /// How far a finger scoop goes past the item, on both sides.
    pub scoop_past: f64,
    /// Space to leave between items that are placed automatically.
    pub gap: f64,
}

impl Default for NewItems {
    fn default() -> Self {
        Self {
            depth: 10.0,
            finger_scoop: true,
            scoop_width: FINGER_SCOOP_WIDTH,
            scoop_past: FINGER_SCOOP_WIDTH / 2.0,
            gap: 3.0,
        }
    }
}

impl NewItems {
    fn scoop(&self, item: &Item) -> FingerScoop {
        item.scoop_across(self.scoop_width, self.scoop_past)
    }
}

type Photo = Result<Option<Loaded>, String>;

pub struct ShadowForm {
    items: Vec<Item>,
    /// The items that were deleted last, and their places in the list.
    deleted: Vec<(usize, Item)>,
    /// What the plan shows, which is slow to work out for every frame.
    planned: Vec<Planned>,
    selected: Option<usize>,
    pub clearance: f64,
    pub new_items: NewItems,
    dragging: Option<Drag>,
    /// Set while the file dialog is open or a photo is being read.
    loading: Option<Receiver<Photo>>,
    import: Option<PhotoImport>,
    pub photo_settings: PhotoSettings,
    error: Option<String>,
}

/// An item in the plan, and what depends on it.
struct Planned {
    item: Item,
    clearance: f64,
    /// Where pockets have to stay.
    space: Vec<[f64; 2]>,
    pocket: Vec<Vec<[f64; 2]>>,
    fits: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    /// How far the pointer is from the middle of the item, in millimetres.
    Move([f64; 2]),
    Turn,
    /// How far the pointer is from the middle of the finger scoop.
    MoveScoop([f64; 2]),
    TurnScoop,
    /// Makes the finger scoop longer or shorter at both ends. This is how far the
    /// end is past the pointer, in millimetres.
    StretchScoop(f64),
    /// Makes it wider or narrower on both sides, in the same way.
    WidenScoop(f64),
}

impl Default for ShadowForm {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            deleted: Vec::new(),
            planned: Vec::new(),
            selected: None,
            clearance: 0.5,
            new_items: NewItems::default(),
            dragging: None,
            loading: None,
            import: None,
            photo_settings: PhotoSettings::default(),
            error: None,
        }
    }
}

impl ShadowForm {
    pub fn options(
        &self,
        units: BinUnits,
        stacking_lip: bool,
        magnet: Option<Magnet>,
    ) -> ShadowBoxOptions {
        ShadowBoxOptions {
            units,
            stacking_lip,
            magnet,
            clearance: self.clearance,
            items: self.items.clone(),
        }
    }

    /// Changes the choices for the photo that is open, and for the next one.
    pub fn use_photo_settings(&mut self, settings: PhotoSettings) {
        self.photo_settings = settings;
        if let Some(import) = &mut self.import {
            import.settings = settings;
        }
    }

    /// Whether there are items in the box, and no photo is being checked.
    pub fn items_are_placed(&self) -> bool {
        !self.items.is_empty() && self.import.is_none()
    }

    /// Whether a file dialog may be open.
    pub fn is_loading(&self) -> bool {
        self.loading.is_some()
    }

    /// Shows the controls. `can_open` is false while another file dialog is open.
    pub fn show(&mut self, ui: &mut egui::Ui, units: BinUnits, can_open: bool) {
        section(ui, "Items", |ui| {
            let can_open = can_open && self.loading.is_none() && self.import.is_none();
            let button = egui::Button::new("Add items from photo…").min_size(half_row(ui));
            if ui
                .add_enabled(can_open, button)
                .on_hover_text("Put items on white A4 or Letter paper, and take a photo from straight above that shows all of the paper")
                .clicked()
            {
                self.start_loading(ui.ctx().clone(), dialog::ask_for_photo);
            }
            millimetres_box(ui, "Clearance", &mut self.clearance, CLEARANCES)
                .on_hover_text("Space round every item");
            if self.import.is_some() || (self.items.is_empty() && self.deleted.is_empty()) {
                return;
            }
            let size = half_row(ui);
            let button = egui::Button::new("Delete all items").min_size(size);
            if ui.add_enabled(!self.items.is_empty(), button).clicked() {
                self.delete(0..self.items.len());
            }
            let button = egui::Button::new("Undo delete").min_size(size);
            if ui.add_enabled(!self.deleted.is_empty(), button).clicked() {
                self.undo_delete();
            }
        });
        if self.import.is_none() {
            self.show_item(ui, units);
        }
    }

    /// Why a photo cannot be dropped at the moment. Opening it would lose what was
    /// done with another one.
    pub fn why_no_drop(&self) -> Option<&'static str> {
        if self.import.is_some() {
            Some(
                "Another photo is being checked. Add its items to the shadow box first, or cancel it.",
            )
        } else if self.loading.is_some() {
            Some("Another photo is being opened.")
        } else {
            None
        }
    }

    /// Opens a photo that was dropped on the window.
    pub fn open_dropped(&mut self, ctx: egui::Context, path: PathBuf) {
        self.start_loading(ctx, || Ok(Some(path)));
    }

    /// Sets why the last photo could not be used, if there is a reason.
    pub fn set_error(&mut self, error: Option<String>) {
        self.error = error;
    }

    /// Says why the last photo could not be used.
    pub fn show_error(&self, ui: &mut egui::Ui) {
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    /// The controls for the selected item.
    fn show_item(&mut self, ui: &mut egui::Ui, units: BinUnits) {
        let Some(selected) = self.selected.filter(|&i| i < self.items.len()) else {
            if !self.items.is_empty() {
                ui.label("Click an item, or use the arrow keys in the plan, to change it.");
            }
            return;
        };
        let new_items = self.new_items;
        let item = &mut self.items[selected];
        let (mut duplicate, mut delete) = (false, false);
        section(ui, "Selected item", |ui| {
            let traced = item.outline_length();
            let mut length = traced * item.scale;
            let response = millimetres_box(ui, "Item length", &mut length, 5.0..=1000.0);
            if response.changed() {
                item.scale = length / traced;
            }
            response.on_hover_text(
                "Measure the item and type its length here. Thick items look larger in photos.",
            );

            let deepest = deepest_pocket(units);
            let mut depth = item.depth.min(deepest);
            let range = SHALLOWEST_POCKET..=deepest;
            let response = millimetres_box(ui, "Pocket depth", &mut depth, range);
            // A lower bin must not lose the choice.
            if response.changed() {
                item.depth = depth;
            }
            response.on_hover_text(format!("Up to {deepest:.1} mm in this bin"));

            degrees_box(ui, "Turn", &mut item.turn);

            let mut has_scoop = item.finger_scoop.is_some();
            switch(ui, &mut has_scoop, "Finger scoop").on_hover_text(
                "Space for fingers on both sides of the item. Drag it in the plan to move it.",
            );
            if has_scoop != item.finger_scoop.is_some() {
                item.finger_scoop = has_scoop.then(|| new_items.scoop(item));
            }
            let limits = scoop_limits(item);
            if let Some(scoop) = &mut item.finger_scoop {
                let names = [
                    (
                        "Scoop along",
                        "Distance from the middle of the item, along its length",
                    ),
                    (
                        "Scoop across",
                        "Distance from the middle of the item, across it",
                    ),
                ];
                for (axis, (name, help)) in names.into_iter().enumerate() {
                    let mut position = scoop.position[axis] * item.scale;
                    let range = limits[0][axis] * item.scale..=limits[1][axis] * item.scale;
                    // The range depends on the width and the item's length, and
                    // typing those must not move the scoop.
                    let number = millimetres(&mut position, range).clamp_existing_to_range(false);
                    let response = field(ui, name, |ui| ui.add(number));
                    if response.changed() {
                        scoop.position[axis] = position / item.scale;
                    }
                    response.on_hover_text(help);
                }
                let range = scoop.width..=LONGEST_SCOOP;
                millimetres_box(ui, "Scoop length", &mut scoop.length, range);
                let range = NARROWEST_FINGER_SCOOP..=scoop.length.min(WIDEST_SCOOP);
                millimetres_box(ui, "Scoop width", &mut scoop.width, range);
                degrees_box(ui, "Scoop turn", &mut scoop.turn)
                    .on_hover_text("Stays the same when the item is turned");
            }
            duplicate = ui.button("Duplicate").clicked();
            delete = ui
                .button("Delete")
                .on_hover_text("Or press the Delete key")
                .clicked();
        });
        if duplicate {
            let mut copy = self.items[selected].clone();
            copy.position = copy.position.map(|v| v + 5.0);
            self.items.push(copy);
            self.selected = Some(self.items.len() - 1);
        }
        if delete {
            self.delete(selected..selected + 1);
        }
    }

    /// Takes items out of the box. Only the last ones can be put back.
    fn delete(&mut self, places: std::ops::Range<usize>) {
        let first = places.start;
        let items = self.items.drain(places);
        self.deleted = items
            .enumerate()
            .map(|(i, item)| (first + i, item))
            .collect();
        self.selected = None;
        self.dragging = None;
    }

    fn undo_delete(&mut self) {
        for (place, item) in std::mem::take(&mut self.deleted) {
            // There may be fewer items than there were.
            let place = place.min(self.items.len());
            self.items.insert(place, item);
            self.selected = Some(place);
        }
    }

    /// Fills `ui` with the photo being checked. Returns false if there is none.
    pub fn show_photo(&mut self, ui: &mut egui::Ui, units: &mut BinUnits, lip: bool) -> bool {
        let Some(import) = &mut self.import else {
            return false;
        };
        let last = import.settings;
        let choice = import.show(ui);
        if import.settings != last {
            self.photo_settings = import.settings;
        }
        if let Some(choice) = choice {
            self.import = None;
            // This can only be about another photo that was dropped meanwhile.
            self.error = None;
            if let Choice::Add(shapes) = choice {
                self.add(shapes, units, lip);
            }
            ui.ctx().request_repaint();
        }
        true
    }

    /// Adds items where there is space for them, in a larger bin if needed.
    fn add(&mut self, shapes: Vec<Shape>, units: &mut BinUnits, lip: bool) {
        for shape in shapes {
            let mut item = Item {
                outline: shape.outline.into(),
                scale: 1.0,
                position: [0.0; 2],
                turn: 0.0,
                depth: self.new_items.depth,
                finger_scoop: None,
            };
            while !self.place(&mut item, *units, lip) {
                let (length, width) = (units.length, units.width);
                let can_grow = [length < MAX_UNITS.length, width < MAX_UNITS.width];
                let long = item.outline_length() > f64::from(length) * 42.0 - 8.0;
                match can_grow {
                    [true, _] if long || length <= width => units.length += 1,
                    [_, true] => units.width += 1,
                    [true, _] => units.length += 1,
                    // The layout shows that it does not fit.
                    _ => break,
                }
            }
            self.items.push(item);
            self.selected = Some(self.items.len() - 1);
        }
    }

    /// Looks for a free place, either way round, with any finger scoop across the item.
    /// Returns false if there is none.
    fn place(&self, item: &mut Item, units: BinUnits, lip: bool) -> bool {
        let options = self.options(units, lip, None);
        let [low, high] = bounds(&options.space());
        let taken: Vec<_> = self
            .items
            .iter()
            .map(|item| bounds(&item.pocket(self.clearance).concat()))
            .collect();
        let NewItems {
            finger_scoop, gap, ..
        } = self.new_items;
        let new_scoop = |item: &Item| finger_scoop.then(|| self.new_items.scoop(item));
        for turn in [0.0, 90.0] {
            item.turn = turn;
            item.position = [0.0; 2];
            item.finger_scoop = new_scoop(item);
            let [min, max] = bounds(&item.pocket(self.clearance).concat());
            // From the back left, moving right and then to the front.
            let steps = |space: f64| {
                let count = (space / 2.0).floor();
                (0..=count.max(0.0) as u32).map(|i| f64::from(i) * 2.0)
            };
            let room = [0, 1].map(|i| (high[i] - low[i]) - (max[i] - min[i]));
            if room.iter().any(|&room| room < 0.0) {
                continue;
            }
            for down in steps(room[1]) {
                for right in steps(room[0]) {
                    let position = [low[0] - min[0] + right, high[1] - max[1] - down];
                    let is_free = taken.iter().all(|[taken_min, taken_max]| {
                        (0..2).any(|i| {
                            position[i] + min[i] >= taken_max[i] + gap
                                || position[i] + max[i] + gap <= taken_min[i]
                        })
                    });
                    item.position = position;
                    if is_free && options.fits(item) {
                        return true;
                    }
                }
            }
        }
        item.turn = 0.0;
        item.position = [0.0; 2];
        item.finger_scoop = new_scoop(item);
        false
    }

    /// Fills `ui` with a plan of the box, for moving and turning the items.
    pub fn show_plan(&mut self, ui: &mut egui::Ui, options: &ShadowBoxOptions) {
        self.update_plan(options);
        if self.planned.iter().any(|planned| !planned.fits) {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "The part of an item outside the box will be missing.",
            );
        }
        let (_, rect) = ui.allocate_space(ui.available_size());
        // Automatic names change with the controls and messages before the plan, which
        // would take the keyboard away from it.
        let response = ui.interact(
            rect,
            egui::Id::unique("plan"),
            egui::Sense::click_and_drag(),
        );
        self.select_with_keys(ui, &response);
        response.widget_info(|| {
            let count = self.items.len();
            let selected = self.selected.map(|i| format!("Item {} of {count}", i + 1));
            egui::WidgetInfo {
                current_text_value: selected,
                ..egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), "Plan of the items")
            }
        });
        let inner = rect.shrink(8.0);
        if !inner.is_positive() {
            return;
        }
        let [length, width, _] = options.outside_size();
        let size = egui::vec2(length as f32, width as f32);
        let scale = (inner.size() / size).min_elem();
        let to_screen = |[x, y]: [f64; 2]| inner.center() + egui::vec2(x as f32, -y as f32) * scale;
        let to_box = |point: egui::Pos2| {
            let point = (point - inner.center()) / scale;
            [f64::from(point.x), f64::from(-point.y)]
        };
        self.drag_items(ui, &response, to_screen, to_box);
        // Not while typing in a box, where these keys delete text, or behind the help.
        let is_elsewhere = ui.ctx().text_edit_focused()
            || !ui.memory(|memory| memory.allows_interaction(ui.layer_id()));
        let is_pressed =
            ui.input(|i| i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace));
        if let Some(selected) = self.selected.filter(|&i| i < self.items.len())
            && is_pressed
            && !is_elsewhere
        {
            self.delete(selected..selected + 1);
            ui.ctx().request_repaint();
        }

        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        let plain = visuals.widgets.noninteractive.fg_stroke.color;
        let highlight = visuals.widgets.active.fg_stroke.color;
        let faint = egui::Color32::from_gray(120);
        if response.has_focus() {
            let stroke = egui::Stroke::new(2.0, highlight);
            painter.rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
        }
        let line = |points: &[[f64; 2]], width: f32, colour: egui::Color32| {
            let points = points.iter().map(|&p| to_screen(p)).collect();
            painter.add(egui::Shape::closed_line(
                points,
                egui::Stroke::new(width, colour),
            ));
        };
        let outside = egui::Rect::from_center_size(inner.center(), size * scale);
        let stroke = egui::Stroke::new(1.5, plain);
        painter.rect_stroke(outside, 3.75 * scale, stroke, egui::StrokeKind::Inside);
        line(&options.space(), 1.0, faint);

        // Dragging may have changed something.
        self.update_plan(options);
        for (i, planned) in self.planned.iter().enumerate() {
            let item = &planned.item;
            let is_selected = self.selected == Some(i);
            let colour = if !planned.fits {
                visuals.error_fg_color
            } else if is_selected {
                highlight
            } else {
                plain
            };
            for outline in &planned.pocket {
                line(outline, 1.0, colour);
            }
            line(&item.placed(), if is_selected { 3.0 } else { 2.0 }, colour);
            if is_selected {
                let middle = to_screen(item.position);
                let scoop = item.scoop_outline().zip(item.scoop_position());
                let scoop_middle = scoop.map(|(outline, position)| {
                    line(&outline, 2.0, colour);
                    to_screen(position)
                });
                let circles = [
                    Some((middle, handle(item, middle, scale))),
                    scoop_middle.zip(scoop_handle(item, to_screen)),
                ];
                for (middle, handle) in circles.into_iter().flatten() {
                    painter.line_segment([middle, handle], egui::Stroke::new(1.0, colour));
                    painter.circle(handle, HANDLE, crate::theme::BACKGROUND, (2.0, colour));
                }
                for at in scoop_squares(item, to_screen).into_iter().flatten() {
                    let square = egui::Rect::from_center_size(at, egui::Vec2::splat(10.0));
                    painter.rect(
                        square,
                        0.0,
                        crate::theme::BACKGROUND,
                        (2.0, colour),
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }
        if self.items.is_empty() {
            painter.text(
                inner.center(),
                egui::Align2::CENTER_CENTER,
                "No items yet",
                egui::TextStyle::Body.resolve(ui.style()),
                plain,
            );
        }
    }

    /// Selects the next or last item with the arrow keys, while the plan has the
    /// keyboard.
    fn select_with_keys(&mut self, ui: &egui::Ui, response: &egui::Response) {
        if !response.has_focus() {
            return;
        }
        // These keys would go to another control.
        let filter = egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(response.id, filter));
        let count = self.items.len();
        if count == 0 || self.dragging.is_some() {
            return;
        }
        let is_pressed =
            |keys: [egui::Key; 2]| ui.input(|i| keys.iter().any(|&k| i.key_pressed(k)));
        let selected = self.selected.filter(|&i| i < count);
        if is_pressed([egui::Key::ArrowRight, egui::Key::ArrowDown]) {
            self.selected = Some(selected.map_or(0, |i| (i + 1) % count));
        } else if is_pressed([egui::Key::ArrowLeft, egui::Key::ArrowUp]) {
            self.selected = Some(selected.map_or(count - 1, |i| (i + count - 1) % count));
        } else {
            return;
        }
        // The controls for the item come before the plan.
        ui.ctx().request_repaint();
    }

    /// Works out what has changed in the plan.
    fn update_plan(&mut self, options: &ShadowBoxOptions) {
        let (clearance, space) = (self.clearance, options.space());
        self.planned.truncate(self.items.len());
        for (i, item) in self.items.iter().enumerate() {
            let last = self.planned.get(i);
            if last.is_some_and(|last| {
                last.item == *item && last.clearance == clearance && last.space == space
            }) {
                continue;
            }
            let planned = Planned {
                item: item.clone(),
                clearance,
                space: space.clone(),
                pocket: item.pocket(clearance),
                fits: options.fits(item),
            };
            match self.planned.get_mut(i) {
                Some(last) => *last = planned,
                None => self.planned.push(planned),
            }
        }
    }

    fn drag_items(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        to_screen: impl Fn([f64; 2]) -> egui::Pos2 + Copy,
        to_box: impl Fn(egui::Pos2) -> [f64; 2],
    ) {
        let scale = to_screen([1.0, 0.0]).x - to_screen([0.0; 2]).x;
        let selected = self.selected.and_then(|i| self.items.get(i));
        let circle_at = |point: egui::Pos2| {
            let item = selected?;
            let circles = [
                (
                    Drag::Turn,
                    Some(handle(item, to_screen(item.position), scale)),
                ),
                (Drag::TurnScoop, scoop_handle(item, to_screen)),
            ];
            // The squares may be past the edges of a small scoop, which must not
            // jump there.
            let [end, side] = scoop_size_at(item, to_box(point)).unwrap_or_default();
            let scoop = item.finger_scoop;
            let [length, width] = scoop.map_or([0.0; 2], |scoop| [scoop.length, scoop.width]);
            let drags = [
                Drag::StretchScoop(length / 2.0 - end),
                Drag::WidenScoop(width / 2.0 - side),
            ];
            let squares = scoop_squares(item, to_screen).into_iter().flatten();
            let squares = drags.into_iter().zip(squares.map(Some));
            let near = circles
                .into_iter()
                .chain(squares)
                .filter_map(|(drag, circle)| {
                    let distance = circle?.distance(point);
                    (distance < 2.0 * HANDLE).then_some((drag, distance))
                });
            near.min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(drag, _)| drag)
        };
        // The item or finger scoop at a point, and what dragging it does. The last
        // one is drawn on top, and items are above scoops.
        let under = |point: egui::Pos2| {
            let point = to_box(point);
            let from = |middle: [f64; 2]| [point[0] - middle[0], point[1] - middle[1]];
            let items = || self.items.iter().enumerate().rev();
            let item = items()
                .find(|(_, item)| is_inside(point, &item.placed()))
                .map(|(i, item)| (i, Drag::Move(from(item.position))));
            item.or_else(|| {
                items().find_map(|(i, item)| {
                    let is_in_scoop = is_inside(point, &item.scoop_outline()?);
                    is_in_scoop.then_some((i, Drag::MoveScoop(from(item.scoop_position()?))))
                })
            })
        };

        if let Some(pointer) = response.hover_pos() {
            let circle = circle_at(pointer);
            if circle.is_some() || under(pointer).is_some() {
                ui.set_cursor_icon(egui::CursorIcon::Grab);
            }
            if self.dragging.is_none()
                && let Some(circle) = circle
            {
                response.clone().on_hover_text(match circle {
                    Drag::TurnScoop => "Drag to turn the finger scoop",
                    Drag::StretchScoop(_) => "Drag to change the length of the finger scoop",
                    Drag::WidenScoop(_) => "Drag to change the width of the finger scoop",
                    _ => "Drag to turn the item",
                });
            }
        }
        if response.drag_started()
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            if let Some(circle) = circle_at(start) {
                self.dragging = Some(circle);
            } else {
                (self.selected, self.dragging) = under(start).unzip();
            }
        } else if response.clicked_by(egui::PointerButton::Primary)
            && let Some(point) = response.interact_pointer_pos()
            && circle_at(point).is_none()
        {
            self.selected = under(point).map(|(i, _)| i);
        }
        if !response.dragged() {
            self.dragging = None;
        }

        let item = self.selected.and_then(|i| self.items.get_mut(i));
        let pointer = response.interact_pointer_pos().map(to_box);
        if let (Some(item), Some(pointer), Some(dragging)) = (item, pointer, self.dragging) {
            let before = (item.position, item.turn, item.finger_scoop);
            match dragging {
                Drag::Move(offset) => {
                    item.position = [pointer[0] - offset[0], pointer[1] - offset[1]];
                    // Some of it has to stay in reach.
                    let limits = [MAX_UNITS.length, MAX_UNITS.width].map(|n| f64::from(n) * 21.0);
                    for (value, limit) in item.position.iter_mut().zip(limits) {
                        *value = value.clamp(-limit, limit);
                    }
                }
                Drag::Turn => {
                    item.turn = direction(item.position, pointer);
                }
                Drag::MoveScoop(offset) => {
                    let middle = [pointer[0] - offset[0], pointer[1] - offset[1]];
                    move_scoop(item, middle);
                }
                Drag::TurnScoop => {
                    let middle = item.scoop_position();
                    if let Some((scoop, middle)) = item.finger_scoop.as_mut().zip(middle) {
                        scoop.turn = direction(middle, pointer);
                    }
                }
                Drag::StretchScoop(past) => {
                    let size = scoop_size_at(item, pointer);
                    if let Some((scoop, [end, _])) = item.finger_scoop.as_mut().zip(size) {
                        let length = 2.0 * (end + past);
                        scoop.length = length.clamp(scoop.width, LONGEST_SCOOP);
                    }
                }
                Drag::WidenScoop(past) => {
                    let size = scoop_size_at(item, pointer);
                    if let Some((scoop, [_, side])) = item.finger_scoop.as_mut().zip(size) {
                        let widest = scoop.length.min(WIDEST_SCOOP);
                        let width = 2.0 * (side + past);
                        scoop.width = width.clamp(NARROWEST_FINGER_SCOOP, widest);
                    }
                }
            }
            if (item.position, item.turn, item.finger_scoop) != before {
                ui.ctx().request_repaint();
            }
        }
    }

    /// Reads a photo on another thread, which can first wait for the user to choose it.
    fn start_loading(
        &mut self,
        ctx: egui::Context,
        choose: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        let (sender, receiver) = channel();
        self.loading = Some(receiver);
        self.error = None;
        thread::spawn(move || {
            let _repaint = RepaintOnDrop(ctx);
            let sender = sender;
            let loaded = choose().and_then(|path| path.map(|path| load(&path)).transpose());
            // Sending only fails if the app has closed.
            let _ = sender.send(loaded);
        });
    }

    /// Takes in a photo that has been read, and returns whether there was one. Call
    /// this for every frame.
    pub fn check_loading(&mut self) -> bool {
        let Some(receiver) = &self.loading else {
            return false;
        };
        let loaded = match receiver.try_recv() {
            Ok(loaded) => loaded,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                Err("Reading the photo stopped unexpectedly.".to_owned())
            }
        };
        self.loading = None;
        // This also clears any error about a photo that was dropped meanwhile.
        self.error = None;
        match loaded {
            Ok(Some(loaded)) => {
                self.open(loaded);
                return true;
            }
            Ok(None) => {}
            Err(message) => self.error = Some(message),
        }
        false
    }

    fn open(&mut self, loaded: Loaded) {
        self.import = Some(PhotoImport::new(loaded, self.photo_settings));
    }
}

/// Size of the circles for turning an item and its finger scoop.
const HANDLE: f32 = 7.0;

/// Where the circle for turning an item goes, past the end of its length.
fn handle(item: &Item, middle: egui::Pos2, scale: f32) -> egui::Pos2 {
    let (sin, cos) = item.turn.to_radians().sin_cos();
    let reach = (item.outline_length() * item.scale / 2.0) as f32 * scale;
    // Inside the end, so that it stays on screen when the item fills the box.
    let reach = (reach - 2.0 * HANDLE).max(3.0 * HANDLE);
    middle + egui::vec2(cos as f32, -sin as f32) * reach
}

/// Where the circle for turning a finger scoop goes, inside one end.
fn scoop_handle(item: &Item, to_screen: impl Fn([f64; 2]) -> egui::Pos2) -> Option<egui::Pos2> {
    let [x, y] = item.scoop_position()?;
    let FingerScoop { turn, length, .. } = item.finger_scoop?;
    let (sin, cos) = turn.to_radians().sin_cos();
    let reach = length / 2.0;
    let (middle, end) = (
        to_screen([x, y]),
        to_screen([x + reach * cos, y + reach * sin]),
    );
    let way = end - middle;
    Some(middle + way.normalized() * (way.length() - 2.0 * HANDLE).max(3.0 * HANDLE))
}

/// Where the squares for changing the length and width of a finger scoop go: on
/// the end without the circle, and on one side. They keep clear of the middle, so
/// that a small item can still be dragged there.
fn scoop_squares(
    item: &Item,
    to_screen: impl Fn([f64; 2]) -> egui::Pos2,
) -> Option<[egui::Pos2; 2]> {
    let [x, y] = item.scoop_position()?;
    let scoop = item.finger_scoop?;
    let (sin, cos) = scoop.turn.to_radians().sin_cos();
    let (end, side) = (scoop.length / 2.0, scoop.width / 2.0);
    let middle = to_screen([x, y]);
    let edges = [
        [x - end * cos, y - end * sin],
        [x - side * sin, y + side * cos],
    ];
    Some(edges.map(|edge| {
        let way = to_screen(edge) - middle;
        middle + way.normalized() * way.length().max(3.0 * HANDLE)
    }))
}

/// How far a point in the box is from the middle of a finger scoop, towards the
/// end and the side with the squares.
fn scoop_size_at(item: &Item, point: [f64; 2]) -> Option<[f64; 2]> {
    let middle = item.scoop_position()?;
    let [x, y] = [point[0] - middle[0], point[1] - middle[1]];
    let (sin, cos) = item.finger_scoop?.turn.to_radians().sin_cos();
    Some([-(x * cos + y * sin), y * cos - x * sin])
}

/// The angle from one point to another, in degrees. Straight is easy to hit.
fn direction(from: [f64; 2], to: [f64; 2]) -> f64 {
    let turn = (to[1] - from[1]).atan2(to[0] - from[0]).to_degrees();
    let straight = (turn / 90.0).round() * 90.0;
    let is_near = (turn - straight).abs() < 3.0;
    (if is_near { straight } else { turn }).rem_euclid(360.0)
}

/// Where the middle of a finger scoop can go on an item's outline, so that it
/// stays beside the item.
fn scoop_limits(item: &Item) -> [[f64; 2]; 2] {
    let width = item.finger_scoop.map_or(0.0, |scoop| scoop.width);
    let past = width / 2.0 / item.scale;
    let [min, max] = bounds(&item.outline);
    [min.map(|v| v - past), max.map(|v| v + past)]
}

/// Moves the middle of an item's finger scoop to a point in the box.
fn move_scoop(item: &mut Item, to: [f64; 2]) {
    let [min, max] = scoop_limits(item);
    let [x, y] = [to[0] - item.position[0], to[1] - item.position[1]];
    let (sin, cos) = item.turn.to_radians().sin_cos();
    let position = [x * cos + y * sin, y * cos - x * sin];
    if let Some(scoop) = &mut item.finger_scoop {
        scoop.position = [0, 1].map(|i| (position[i] / item.scale).clamp(min[i], max[i]));
    }
}

/// A labelled box for an angle.
fn degrees_box(ui: &mut egui::Ui, name: &str, turn: &mut f64) -> egui::Response {
    let mut value = *turn;
    let number = egui::DragValue::new(&mut value).max_decimals(1).suffix("°");
    let response = field(ui, name, |ui| ui.add(number));
    if response.changed() {
        *turn = value.rem_euclid(360.0);
    }
    response
}

fn bounds(points: &[[f64; 2]]) -> [[f64; 2]; 2] {
    let edge = |pick: fn(f64, f64) -> f64| {
        [0, 1].map(|axis| points.iter().map(|p| p[axis]).reduce(pick).unwrap_or(0.0))
    };
    [edge(f64::min), edge(f64::max)]
}

#[cfg(test)]
impl ShadowForm {
    pub fn open_for_test(&mut self, loaded: Loaded) {
        self.open(loaded);
    }

    pub fn import_settings_for_test(&self) -> Option<PhotoSettings> {
        self.import.as_ref().map(|import| import.settings)
    }

    /// Waits for a photo, or anything else that can come of opening one.
    pub fn load_for_test(&mut self) -> std::sync::mpsc::Sender<Photo> {
        let (sender, receiver) = channel();
        self.loading = Some(receiver);
        sender
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }
}
