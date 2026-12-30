//! Controls that look the same all over the window. They come in two layouts: rows
//! in cards for a sidebar, and one after another in lines for a small window.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, AsIdSalt, Color32, CornerRadius, Layout, Response, RichText, Stroke, Ui,
};

use crate::part::{colour_code, read_colour};
use crate::theme;

/// Marks the area of the sidebar, for the controls in it.
const SIDEBAR: &str = "sidebar";
/// Space between the two controls in a row of a sidebar.
const GAP: f32 = 16.0;

/// Shows controls in a sidebar with this area.
pub fn sidebar<R>(ui: &mut Ui, area: egui::Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    let mark = egui::UiStackInfo::default().with_tag(SIDEBAR);
    let builder = egui::UiBuilder::new().max_rect(area).ui_stack_info(mark);
    ui.scope_builder(builder, |ui| {
        theme::make_roomy(ui);
        add(ui)
    })
    .inner
}

/// Shows controls in rows of two, as in a sidebar.
pub fn rows(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    let mark = egui::UiStackInfo::default().with_tag(SIDEBAR);
    let builder = egui::UiBuilder::new().ui_stack_info(mark);
    ui.scope_builder(builder, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            add(ui);
        });
    });
}

/// Space above and below what scrolls, for the outline of a button, which goes outside
/// it.
const SCROLL_MARGIN: i8 = 2;

/// Shows controls that scroll if they need more than this height, with a bar to drag.
/// Moving to a control with the keyboard scrolls to it. `name` keeps the place, so it
/// must be different for whatever can be shown instead.
pub fn scrolling<R>(
    ui: &mut Ui,
    name: impl AsIdSalt,
    height: f32,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    egui::ScrollArea::vertical()
        .id_salt(name)
        .max_height(height)
        .auto_shrink([false, true])
        .content_margin(egui::Margin::symmetric(0, SCROLL_MARGIN))
        .show(ui, |ui| {
            let layer = ui.layer_id();
            let count = |v: &egui::ViewportState| v.this_pass.widgets.get_layer(layer).count();
            let before = ui.ctx().viewport(count);
            let inner = add(ui);
            scroll_to_focus(ui, before);
            inner
        })
        .inner
}

/// Scrolls to the control that has the keyboard, if it is new. It has to come after
/// the first `before` in this layer.
fn scroll_to_focus(ui: &Ui, before: usize) {
    let id = ui.scope_id().with("focus");
    let focus = ui.memory(|memory| memory.focused());
    let last = ui.data_mut(|data| std::mem::replace(data.get_temp_mut_or_default(id), focus));
    let Some(focus) = focus.filter(|_| focus != last) else {
        return;
    };
    let rect = ui.ctx().viewport(|viewport| {
        let widgets = &viewport.this_pass.widgets;
        let (layer, place) = widgets.order(focus)?;
        let is_here = layer == ui.layer_id() && place >= before;
        widgets.get(focus).filter(|_| is_here).map(|w| w.rect)
    });
    if let Some(rect) = rect {
        // Past the edges, where controls are faded.
        ui.scroll_to_rect(rect.expand2(egui::vec2(0.0, 16.0)), None);
    }
}

/// The least space between a dialog and what is in it.
const DIALOG_MARGIN: f32 = 16.0;

/// Shows the part of a [`dialog`] that scrolls if the window is too low for it. It gets
/// at least `height` if there is space, so that what is below stays in place. `below` is
/// the height of that.
pub fn dialog_page(
    ui: &mut Ui,
    name: impl AsIdSalt,
    height: f32,
    below: f32,
    add: impl FnOnce(&mut Ui),
) {
    /// Between the dialog and the edges of the window.
    const OUTSIDE: f32 = 8.0;

    let above = ui.min_rect().height() + ui.spacing().item_spacing.y;
    let around = 2.0 * (OUTSIDE + DIALOG_MARGIN + 1.0);
    let space = ui.ctx().content_rect().height() - around - above - below;
    // What `ui` has available depends on the last height of the dialog.
    let area = egui::vec2(ui.available_width(), space);
    let area = egui::Rect::from_min_size(ui.cursor().min, area);
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        scrolling(ui, name, space, |ui| {
            ui.set_min_height(height.min(space - 2.0 * f32::from(SCROLL_MARGIN)));
            add(ui);
        });
    });
}

/// Shows something over the rest of the window, with a title and a button to close
/// it. Returns true once it should close.
pub fn dialog(ctx: &egui::Context, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    dialog_with(ctx, title, "Close", add)
}

/// Like [`dialog`], for something that the user can still cancel. Returns true if they
/// did.
pub fn question(ctx: &egui::Context, title: &str, add: impl FnOnce(&mut Ui)) -> bool {
    dialog_with(ctx, title, "Cancel", add)
}

/// `close` is the name of the button that closes it.
fn dialog_with(ctx: &egui::Context, title: &str, close: &str, add: impl FnOnce(&mut Ui)) -> bool {
    /// The most width that is easy to read.
    const WIDTH: f32 = 600.0;

    let modal = egui::Modal::new(egui::Id::unique(title))
        .frame(theme::card().inner_margin(DIALOG_MARGIN))
        .backdrop_color(Color32::from_black_alpha(180));
    let response = modal.show(ctx, |ui| {
        let space = ctx.content_rect().width() - 4.0 * DIALOG_MARGIN;
        ui.set_width(space.min(WIDTH));
        theme::make_roomy(ui);
        let is_closed = ui
            .horizontal(|ui| {
                ui.label(RichText::new(title).size(18.0));
                let end = Layout::right_to_left(Align::Center);
                ui.with_layout(end, |ui| ui.button(close).clicked()).inner
            })
            .inner;
        add(ui);
        is_closed
    });
    response.inner || response.should_close()
}

/// Shows a message over the whole window, including any dialog. Everything behind it
/// still works.
pub fn window_message(ctx: &egui::Context, text: &str, colour: Color32) {
    let window = ctx.content_rect();
    egui::Area::new(egui::Id::unique("window message"))
        .order(egui::Order::Tooltip)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .interactable(false)
        .show(ctx, |ui| {
            let painter = ctx.layer_painter(ui.layer_id());
            painter.rect_filled(window, 0.0, Color32::from_black_alpha(180));
            let stroke = egui::Stroke::new(3.0, colour);
            painter.rect_stroke(window.shrink(8.0), 10.0, stroke, egui::StrokeKind::Inside);
            theme::card().inner_margin(DIALOG_MARGIN).show(ui, |ui| {
                ui.set_max_width(window.width() - 6.0 * DIALOG_MARGIN);
                ui.label(RichText::new(text).size(20.0).color(colour));
            });
        });
}

/// Whether a key went down. Holding it sends more events, which do not count.
pub fn is_pressed_once(
    ctx: &egui::Context,
    wanted: egui::Modifiers,
    wanted_key: egui::Key,
) -> bool {
    let is_wanted = |event: &egui::Event| {
        matches!(
            event,
            egui::Event::Key { key, pressed: true, repeat: false, modifiers, .. }
                if *key == wanted_key && modifiers.matches_exact(wanted)
        )
    };
    ctx.input(|i| i.events.iter().any(is_wanted))
}

pub fn is_sidebar(ui: &Ui) -> bool {
    ui.stack().iter().any(|part| part.tags().contains(SIDEBAR))
}

/// A group of controls. In a sidebar it is a card with a title and two controls in
/// each row.
pub fn section<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    if !is_sidebar(ui) {
        return ui.horizontal_wrapped(add).inner;
    }
    let card = theme::card().show(ui, |ui| {
        ui.set_width(ui.available_width());
        let title = RichText::new(title).size(12.0);
        ui.label(title.color(theme::QUIET));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            add(ui)
        })
        .inner
    });
    card.inner
}

/// Width of one of `count` controls that fill a row of a sidebar.
fn share(ui: &Ui, count: usize, gap: f32) -> f32 {
    // A little less, as rounding must not push the last one to the next row.
    (ui.max_rect().width() - gap * (count - 1) as f32) / count as f32 - 0.5
}

/// The least size of a button that takes up half of a row in a sidebar.
pub fn half_row(ui: &Ui) -> egui::Vec2 {
    if is_sidebar(ui) {
        egui::vec2(share(ui, 2, GAP), 0.0)
    } else {
        egui::Vec2::ZERO
    }
}

/// Starts a new row, unless this one is still empty.
fn start_row(ui: &mut Ui) {
    if ui.available_size_before_wrap().x < ui.max_rect().width() - 1.0 {
        ui.end_row();
    }
}

/// Most controls are at least this wide, and stay with their names.
const CONTROL: f32 = 70.0;

/// A control with its name. In a sidebar this takes up half of a row.
pub fn field(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    field_for(ui, name, CONTROL, add)
}

/// Like [`field`], for a control that is `control` wide. That keeps it with its name.
pub fn field_for(
    ui: &mut Ui,
    name: &str,
    control: f32,
    add: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let width = share(ui, 2, GAP);
    field_with_width(ui, name, width, control, add)
}

/// A control with its name. In a sidebar this takes up a whole row.
pub fn wide_field(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui) -> Response) -> Response {
    let width = share(ui, 1, GAP);
    field_with_width(ui, name, width, CONTROL, add)
}

fn field_with_width(
    ui: &mut Ui,
    name: &str,
    width: f32,
    control: f32,
    add: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let height = ui.spacing().interact_size.y;
    let align = Layout::left_to_right(Align::Center);
    if !is_sidebar(ui) {
        let font = egui::TextStyle::Body.resolve(ui.style());
        let text = ui
            .painter()
            .layout_no_wrap(name.to_owned(), font, Color32::PLACEHOLDER);
        let size = egui::vec2(text.size().x, height);
        if ui.available_size_before_wrap().x < size.x + control {
            start_row(ui);
        }
        let label = ui.allocate_ui_with_layout(size, align, |ui| {
            ui.set_min_size(size);
            ui.label(name)
        });
        return add(ui).labelled_by(label.inner.id);
    }
    let size = egui::vec2(width, height);
    let cell = ui.allocate_ui_with_layout(size, align, |ui| {
        ui.set_min_size(size);
        let label = ui.label(name);
        let end = Layout::right_to_left(Align::Center);
        ui.with_layout(end, |ui| add(ui).labelled_by(label.id))
            .inner
    });
    cell.inner
}

/// Space between a number box and the buttons beside it.
const STEP_GAP: f32 = 2.0;

/// A box for a whole number, between buttons that change it by one. `size` is for all
/// of this, and `name` tells screen readers what the buttons change.
pub fn stepper(
    ui: &mut Ui,
    name: &str,
    value: &mut u32,
    range: RangeInclusive<u32>,
    size: egui::Vec2,
) -> Response {
    let name = name.to_lowercase();
    let (min, max) = (*range.start(), *range.end());
    let number = egui::vec2(size.x - 2.0 * (size.y + STEP_GAP), size.y);
    let row = ui.horizontal(|ui| {
        let spacing = ui.spacing_mut();
        spacing.item_spacing.x = STEP_GAP;
        // The usual padding and least width would make these wider than asked for.
        spacing.button_padding.x = 3.0;
        spacing.interact_size.x = number.x;
        if step_button(ui, "−", &format!("Decrease {name}"), *value > min, size.y) {
            *value -= 1;
        }
        let number = ui.add_sized(number, egui::DragValue::new(value).range(range));
        if step_button(ui, "+", &format!("Increase {name}"), *value < max, size.y) {
            *value += 1;
        }
        number
    });
    row.inner
}

/// A box for a number that shows at most this many decimals. The number only changes if
/// that shows, as going through the box would round it otherwise.
pub fn number_box(value: &mut f64, decimals: usize) -> egui::DragValue<'_> {
    let shown = move |value: f64| format!("{value:.decimals$}");
    let get_set = move |new: Option<f64>| {
        *value = new
            .filter(|&new| shown(new) != shown(*value))
            .unwrap_or(*value);
        *value
    };
    egui::DragValue::from_get_set(get_set).max_decimals(decimals)
}

/// A square button with a sign on it. Returns true if it was clicked.
fn step_button(ui: &mut Ui, sign: &str, name: &str, is_enabled: bool, size: f32) -> bool {
    let button = egui::Button::new(sign).min_size(egui::Vec2::splat(size));
    let response = ui.add_enabled(is_enabled, button);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, is_enabled, name));
    response.clicked()
}

/// A switch with its name, which is part of what can be clicked.
pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    const TRACK: egui::Vec2 = egui::vec2(32.0, 18.0);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, Color32::PLACEHOLDER);
    let is_row = is_sidebar(ui);
    let gap = 6.0;
    let width = if is_row {
        share(ui, 2, GAP)
    } else {
        TRACK.x + gap + text.size().x
    };
    let size = egui::vec2(width, ui.spacing().interact_size.y.max(TRACK.y));
    let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, name)
    });

    let colour = ui.style().interact(&response).text_color();
    let middle = rect.center().y;
    let (track_left, text_left) = if is_row {
        (rect.right() - TRACK.x, rect.left())
    } else {
        (rect.left(), rect.left() + TRACK.x + gap)
    };
    let track = egui::Rect::from_min_size(egui::pos2(track_left, middle - TRACK.y / 2.0), TRACK);
    let along = ui.ctx().animate_bool_responsive(response.id, *on);
    let (fill, knob) = if *on {
        (theme::ACCENT, theme::BACKGROUND)
    } else {
        (theme::BACKGROUND, theme::OUTLINE)
    };
    let is_pointed_at = response.hovered() || response.has_focus();
    let edge = match (is_pointed_at, *on) {
        // The accent would not show against itself.
        (true, true) => theme::TEXT,
        (_, true) | (true, false) => theme::ACCENT,
        (false, false) => theme::OUTLINE,
    };
    let painter = ui.painter();
    let radius = TRACK.y / 2.0;
    let stroke = Stroke::new(1.5, edge);
    painter.rect(track, radius, fill, stroke, egui::StrokeKind::Inside);
    let x = egui::lerp(track.left() + radius..=track.right() - radius, along);
    painter.circle_filled(egui::pos2(x, middle), radius - 4.0, knob);
    let text_at = egui::pos2(text_left, middle - text.size().y / 2.0);
    painter.galley(text_at, text, colour);
    response
}

/// A button that stays pressed while it is on.
fn choice(ui: &mut Ui, on: bool, name: &str, size: egui::Vec2) -> Response {
    if on {
        main_button(ui, true, name, size)
    } else {
        ui.add(egui::Button::new(name).min_size(size))
    }
}

/// Space between buttons that belong together in a sidebar.
const BUTTON_GAP: f32 = 4.0;

/// Shows buttons that belong together. `add` gets the size for each, which fills
/// a row in a sidebar.
fn button_row(ui: &mut Ui, count: usize, add: impl FnOnce(&mut Ui, egui::Vec2)) {
    let height = ui.spacing().interact_size.y;
    if !is_sidebar(ui) {
        add(ui, egui::vec2(0.0, height));
        return;
    }
    start_row(ui);
    let size = egui::vec2(share(ui, count, BUTTON_GAP), height);
    let row = egui::vec2(share(ui, 1, 0.0), height);
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = BUTTON_GAP;
        add(ui, size);
    });
}

/// Buttons for picking one of a few. Each has a value, a name and a hint.
pub fn choices<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, options: &[(T, &str, &str)]) {
    button_row(ui, options.len(), |ui, size| {
        for &(option, name, help) in options {
            let is_on = *value == option;
            let response = choice(ui, is_on, name, size);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::RadioButton, ui.is_enabled(), is_on, name)
            });
            if response.clicked() {
                *value = option;
            }
            if !help.is_empty() {
                response.on_hover_text(help);
            }
        }
    });
}

/// Buttons that each turn something on and off.
pub fn toggles(ui: &mut Ui, options: &mut [(&mut bool, &str)]) {
    button_row(ui, options.len(), |ui, size| {
        for (on, name) in options {
            let response = choice(ui, **on, name, size);
            if response.clicked() {
                **on = !**on;
            }
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), **on, *name)
            });
        }
    });
}

/// The button for what the user most likely wants to do next.
pub fn main_button(ui: &mut Ui, is_enabled: bool, name: &str, size: egui::Vec2) -> Response {
    let text = RichText::new(name).color(theme::ON_ACCENT).strong();
    let button = egui::Button::new(text).fill(theme::ACCENT).min_size(size);
    let response = ui.add_enabled(is_enabled, button);
    // The usual outline would not show against the fill.
    if response.hovered() || response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            CornerRadius::same(theme::ROUNDING),
            Stroke::new(2.0, theme::TEXT),
            egui::StrokeKind::Outside,
        );
    }
    response
}

/// Colours that filament often comes in.
const COMMON_COLOURS: [(&str, [u8; 3]); 12] = [
    ("White", [255, 255, 255]),
    ("Grey", [128, 128, 128]),
    ("Black", [0, 0, 0]),
    ("Brown", [121, 68, 36]),
    ("Red", [208, 32, 32]),
    ("Orange", [255, 128, 0]),
    ("Yellow", [255, 214, 0]),
    ("Green", [24, 140, 60]),
    ("Light blue", [90, 180, 235]),
    ("Blue", [20, 80, 200]),
    ("Purple", [120, 50, 170]),
    ("Pink", [245, 130, 175]),
];

/// The colour's name if it is a common one, and otherwise its code.
fn colour_name(colour: [u8; 3]) -> String {
    let common = COMMON_COLOURS.iter().find(|(_, value)| *value == colour);
    common.map_or_else(|| colour_code(colour), |(name, _)| (*name).to_owned())
}

/// A small square of a colour, to put before its name.
fn swatch([r, g, b]: [u8; 3]) -> egui::Atom<'static> {
    egui::Atom::paint(egui::Vec2::splat(14.0), move |ui, args| {
        ui.painter().rect(
            args.rect,
            3.0,
            Color32::from_rgb(r, g, b),
            Stroke::new(1.0, theme::OUTLINE),
            egui::StrokeKind::Inside,
        );
    })
}

/// A list of common colours, with a box in it for the code of any other.
/// `id` tells it from other lists near it.
pub fn colour_box(ui: &mut Ui, id: &str, colour: &mut [u8; 3]) -> Response {
    egui::ComboBox::from_id_salt(id)
        .width(118.0)
        .height(300.0)
        .selected_text((swatch(*colour), colour_name(*colour)))
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            if common_colours(ui, colour) | code_box(ui, colour) {
                ui.close();
            }
        })
        .response
}

/// Returns true if one was chosen.
fn common_colours(ui: &mut Ui, colour: &mut [u8; 3]) -> bool {
    let size = egui::vec2(100.0, ui.spacing().interact_size.y);
    let mut is_chosen = false;
    // Two columns, so that the list fits in the smallest window.
    ui.horizontal(|ui| {
        for column in COMMON_COLOURS.chunks(COMMON_COLOURS.len() / 2) {
            ui.vertical(|ui| {
                for &(name, value) in column {
                    let content = (swatch(value), name, egui::Atom::grow());
                    let option = egui::Button::selectable(*colour == value, content);
                    if ui.add(option.min_size(size)).clicked() {
                        *colour = value;
                        is_chosen = true;
                    }
                }
            });
        }
    });
    is_chosen
}

/// A box for typing the code of a colour, which is used as soon as it is complete.
/// Returns true if Enter was pressed after that.
fn code_box(ui: &mut Ui, colour: &mut [u8; 3]) -> bool {
    let id = ui.make_persistent_id("code");
    // What is typed is kept until the box is left, as it may not be a code yet.
    let typed = ui.data(|data| data.get_temp::<String>(id));
    let is_typing = ui.memory(|memory| memory.has_focus(id));
    let mut text = typed
        .filter(|_| is_typing)
        .unwrap_or_else(|| colour_code(*colour));
    let response = ui
        .horizontal(|ui| {
            let label = ui.label("Code");
            let edit = egui::TextEdit::singleline(&mut text)
                .id(id)
                .desired_width(80.0);
            ui.add(edit).labelled_by(label.id)
        })
        .inner
        .on_hover_text("Such as #FF8000: two digits each for red, green and blue");
    if response.gained_focus() {
        // So that typing replaces the last code.
        let mut state = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        let all = egui::text::CCursorRange::select_all_str(&text);
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), id);
    }
    let code = read_colour(&text);
    if response.changed()
        && let Some(code) = code
    {
        *colour = code;
    }
    ui.data_mut(|data| data.insert_temp(id, text));
    response.lost_focus() && code.is_some() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn harness(colour: [u8; 3]) -> Harness<'static, [u8; 3]> {
        Harness::builder().build_ui_state(
            |ui, colour| {
                theme::apply(ui.ctx());
                field(ui, "Colour", |ui| colour_box(ui, "colour", colour));
            },
            colour,
        )
    }

    fn open(harness: &mut Harness<'_, [u8; 3]>) {
        let role = egui::accesskit::Role::ComboBox;
        harness.get_by_role_and_label(role, "Colour").click();
        harness.run();
    }

    /// What a screen reader says that the box holds.
    fn shown(harness: &Harness<'_, [u8; 3]>) -> Option<String> {
        let role = egui::accesskit::Role::ComboBox;
        harness.get_by_role_and_label(role, "Colour").value()
    }

    /// Clicks the box for a code and types, which replaces what is in it.
    fn type_code(harness: &mut Harness<'_, [u8; 3]>, code: &str) {
        let role = egui::accesskit::Role::TextInput;
        harness.get_by_role_and_label(role, "Code").click();
        harness.run();
        harness.event(egui::Event::Text(code.to_owned()));
        harness.run();
    }

    #[test]
    fn every_common_colour_can_be_chosen_by_name() {
        let mut harness = harness([1, 2, 3]);
        for (name, colour) in COMMON_COLOURS {
            open(&mut harness);
            harness.get_by_label(name).click();
            harness.run();
            assert_eq!(*harness.state(), colour, "{name}");
            assert_eq!(shown(&harness).as_deref(), Some(name));
            assert!(!egui::Popup::is_any_open(&harness.ctx), "{name}");
        }
    }

    #[test]
    fn other_colours_can_be_typed_as_a_code() {
        let mut harness = harness([255; 3]);
        open(&mut harness);
        // Nothing changes until the code is complete.
        type_code(&mut harness, "#FF80");
        assert_eq!(*harness.state(), [255; 3]);
        harness.event(egui::Event::Text("01".to_owned()));
        harness.run();
        assert_eq!(*harness.state(), [255, 128, 1]);
        assert_eq!(shown(&harness).as_deref(), Some("#FF8001"));
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert!(!egui::Popup::is_any_open(&harness.ctx));

        // What makes no sense is dropped.
        open(&mut harness);
        type_code(&mut harness, "orange");
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(*harness.state(), [255, 128, 1]);
        let role = egui::accesskit::Role::TextInput;
        let code = harness.get_by_role_and_label(role, "Code").value();
        assert_eq!(code.as_deref(), Some("#FF8001"));
    }

    #[test]
    fn a_colour_can_be_chosen_with_the_keyboard() {
        let mut harness = harness([255; 3]);
        harness.key_press(egui::Key::Tab);
        harness.run();
        harness.key_press(egui::Key::Space);
        harness.run();
        let is_focused =
            |harness: &Harness<'_, [u8; 3]>, name| harness.get_by_label(name).is_focused();
        harness.key_press(egui::Key::Tab);
        harness.run();
        harness.key_press(egui::Key::Tab);
        harness.run();
        assert!(is_focused(&harness, "Grey"));
        harness.key_press(egui::Key::ArrowDown);
        harness.run();
        assert!(is_focused(&harness, "Black"));
        harness.key_press(egui::Key::Enter);
        harness.run();
        assert_eq!(shown(&harness).as_deref(), Some("Black"));
    }
}
