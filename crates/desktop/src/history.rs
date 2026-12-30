//! Undo and redo.

use eframe::egui;

use crate::snapshot::Snapshot;

/// The most changes that can be undone.
const MOST: usize = 200;

/// The part at some point, and the item that was selected then.
#[derive(Debug, Clone)]
pub struct Step {
    pub part: Snapshot,
    pub selected: Option<usize>,
}

/// Which way to go through the changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    Undo,
    Redo,
}

/// What the user is doing. Everything that changes meanwhile is one change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Doing {
    /// Holding a mouse button down, as in a drag.
    Pressing,
    /// Typing in this box.
    Typing(egui::Id),
}

impl Doing {
    fn now(ctx: &egui::Context) -> Option<Self> {
        // Letting go is still part of a drag, and is when a click counts.
        if ctx.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
            return Some(Self::Pressing);
        }
        let focused = ctx.memory(|memory| memory.focused());
        focused
            .filter(|_| ctx.text_edit_focused())
            .map(Self::Typing)
    }
}

/// The changes to the part. Give it the part for every frame.
#[derive(Default)]
pub struct History {
    /// The part in the last frame.
    last: Option<Step>,
    undo: Vec<Step>,
    redo: Vec<Step>,
    doing: Option<Doing>,
    /// Whether what the user is doing has already changed the part.
    has_changed: bool,
    /// Whether a mouse button was down in the last frame.
    was_down: bool,
    /// Whether the box being typed in has text that did not change the part, such as
    /// none at all in a number box.
    is_unused: bool,
}

impl History {
    /// Takes in the part as it is at the end of a frame.
    pub fn watch(&mut self, ctx: &egui::Context, part: Snapshot, selected: Option<usize>) {
        let doing = Doing::now(ctx);
        let (is_down, is_pressed) = ctx.input(|i| (i.pointer.any_down(), i.pointer.any_pressed()));
        let is_new_press = is_pressed && !self.was_down;
        if doing.is_none() || doing != self.doing || is_new_press {
            self.has_changed = false;
            self.is_unused = false;
        }
        (self.doing, self.was_down) = (doing, is_down);

        let now = Step { part, selected };
        let Some(last) = &mut self.last else {
            self.last = Some(now);
            return;
        };
        if last.part == now.part {
            last.selected = selected;
            self.is_unused |= matches!(doing, Some(Doing::Typing(_))) && is_text_edited(ctx);
            return;
        }
        self.is_unused = false;
        self.redo.clear();
        let last = std::mem::replace(last, now);
        if !self.has_changed {
            self.has_changed = true;
            if self.undo.len() == MOST {
                self.undo.remove(0);
            }
            self.undo.push(last);
        } else if self.undo.last().map(|step| &step.part) == self.last.as_ref().map(|now| &now.part)
        {
            // It is back to how it was before.
            self.undo.pop();
            self.has_changed = false;
        }
    }

    pub fn can_go(&self, way: Way) -> bool {
        !match way {
            Way::Undo => &self.undo,
            Way::Redo => &self.redo,
        }
        .is_empty()
    }

    /// Goes to the part before or after a change, if there is one, and returns it.
    pub fn go(&mut self, way: Way) -> Option<Step> {
        let (from, to) = match way {
            Way::Undo => (&mut self.undo, &mut self.redo),
            Way::Redo => (&mut self.redo, &mut self.undo),
        };
        let step = from.pop()?;
        to.extend(self.last.replace(step.clone()));
        // Typing more in the same box is another change.
        self.has_changed = false;
        Some(step)
    }

    /// Puts back the number in a box with text that did not change the part. Returns
    /// false if there is none.
    pub fn drop_unused_text(&mut self, ctx: &egui::Context) -> bool {
        let Some(Doing::Typing(id)) = self.doing.filter(|_| self.is_unused) else {
            return false;
        };
        self.is_unused = false;
        // A number box shows its number again without the keyboard.
        ctx.memory_mut(|memory| memory.surrender_focus(id));
        true
    }
}

/// Whether the box that has the keyboard gets text or loses some.
fn is_text_edited(ctx: &egui::Context) -> bool {
    let is_edit = |event: &egui::Event| {
        matches!(
            event,
            egui::Event::Text(_)
                | egui::Event::Paste(_)
                | egui::Event::Cut
                | egui::Event::Key {
                    key: egui::Key::Backspace | egui::Key::Delete,
                    pressed: true,
                    ..
                }
        )
    };
    ctx.input(|i| i.events.iter().any(is_edit))
}

/// Takes the keys for undo and redo out of the input, in the order they were pressed.
/// Boxes for text would use them for their own undo otherwise.
pub fn take_keys(ctx: &egui::Context) -> Vec<Way> {
    let mut ways = Vec::new();
    ctx.input_mut(|i| {
        i.events.retain(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            let is = |wanted, with| *key == wanted && modifiers.matches_exact(with);
            let ctrl = egui::Modifiers::COMMAND;
            let shift = ctrl | egui::Modifiers::SHIFT;
            let way = if is(egui::Key::Z, ctrl) {
                Way::Undo
            } else if is(egui::Key::Z, shift) || is(egui::Key::Y, ctrl) {
                Way::Redo
            } else {
                return true;
            };
            ways.push(way);
            false
        });
    });
    ways
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gridfinity::Item;

    use super::*;
    use crate::settings::Settings;

    #[test]
    fn many_changes_share_the_outlines() {
        let outline: Arc<[[f64; 2]]> = vec![[0.0, 0.0]; 1000].into();
        let item = Item {
            outline: Arc::clone(&outline),
            scale: 1.0,
            position: [0.0; 2],
            turn: 0.0,
            depth: 10.0,
            finger_scoop: None,
        };
        let ctx = egui::Context::default();
        let mut history = History::default();
        let mut part = Snapshot::new(&Settings::default(), vec![item]);
        for i in 0..MOST + 50 {
            part.items[0].position[0] = i as f64;
            history.watch(&ctx, part.clone(), Some(0));
        }
        assert_eq!(history.undo.len(), MOST);
        // The oldest ones were dropped.
        assert_eq!(history.undo[0].part.items[0].position[0], 49.0);
        let copies = history.undo.iter().map(|step| &step.part.items[0].outline);
        assert!(copies.into_iter().all(|copy| Arc::ptr_eq(copy, &outline)));
    }
}
