//! The project that is open: saving and opening it without losing any changes.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use eframe::egui::{self, KeyboardShortcut, Modifiers, RichText};

use crate::dialog;
use crate::preview::RepaintOnDrop;
use crate::project;
use crate::snapshot::Snapshot;
use crate::theme;
use crate::widgets::{main_button, question};

/// What the user can do with a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Open,
    Save,
    SaveAs,
}

impl Command {
    /// Every command with its name, and its keys if it has any.
    pub const ALL: [(Self, &str, Option<KeyboardShortcut>); 3] = [
        (
            Self::Open,
            "Open project…",
            Some(KeyboardShortcut::new(Modifiers::COMMAND, egui::Key::O)),
        ),
        (
            Self::Save,
            "Save project",
            // Ctrl+S saves an STL file.
            Some(KeyboardShortcut::new(
                Modifiers::COMMAND.plus(Modifiers::SHIFT),
                egui::Key::S,
            )),
        ),
        (Self::SaveAs, "Save project as…", None),
    ];
}

/// What takes the place of the part, and with it any changes that are not saved.
pub enum Next {
    Close,
    /// Use the part from this file.
    Use(PathBuf, Box<Snapshot>),
}

/// An answer about changes that are not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Save,
    GoOn,
    Cancel,
}

/// The file and the part in it, or `None` if the user cancelled. An error is a message
/// for them.
type Done = Result<Option<(PathBuf, Snapshot)>, String>;

pub struct Projects {
    /// The file that the part was opened from or saved in.
    file: Option<PathBuf>,
    /// The part in the file, or the one that the app started with.
    saved: Snapshot,
    /// Set while a project is being saved or opened, including while the file dialog is
    /// open. Says which of them it is.
    work: Option<(Command, Receiver<Done>)>,
    /// What waits for an answer about changes that are not saved.
    pub next: Option<Next>,
    /// Whether the user agreed to close the app.
    pub may_close: bool,
}

impl Projects {
    /// Starts with a part that is not in a file, and does not have to be.
    pub fn new(part: Snapshot) -> Self {
        Self {
            file: None,
            saved: part,
            work: None,
            next: None,
            may_close: false,
        }
    }

    pub fn file(&self) -> Option<&Path> {
        self.file.as_deref()
    }

    /// Whether this part is different from the one that was saved last.
    pub fn is_changed(&self, part: &Snapshot) -> bool {
        self.saved != *part
    }

    /// Whether a file dialog may be open.
    pub fn is_busy(&self) -> bool {
        self.work.is_some()
    }

    /// Takes over a part that is the same as in this file.
    pub fn set_saved(&mut self, file: PathBuf, part: Snapshot) {
        (self.file, self.saved) = (Some(file), part);
    }

    /// Opens a project on another thread. `choose` returns the file, or `None` if the
    /// user cancelled.
    pub fn open(
        &mut self,
        ctx: egui::Context,
        choose: impl FnOnce() -> Result<Option<PathBuf>, String> + Send + 'static,
    ) {
        self.start(ctx, Command::Open, move || {
            let Some(path) = choose()? else {
                return Ok(None);
            };
            let part = project::open(&path)?;
            Ok(Some((path, part)))
        });
    }

    /// Saves a project on another thread, in the same file again if it has one. If it
    /// does not, or for [`Command::SaveAs`], this asks for one and suggests `name`.
    /// `writing` is locked while the file is written.
    pub fn save(
        &mut self,
        ctx: egui::Context,
        command: Command,
        part: Snapshot,
        name: String,
        writing: Arc<Mutex<()>>,
    ) {
        let file = self.file.clone();
        self.start(ctx, command, move || {
            let is_new_name = command == Command::SaveAs || file.is_none();
            let path = if is_new_name {
                let extension = project::EXTENSION;
                let last = file.unwrap_or_else(|| format!("{name}.{extension}").into());
                dialog::ask_where_to_save(&last, "project", extension)?
            } else {
                file
            };
            let Some(path) = path else { return Ok(None) };
            let _writing = writing.lock();
            let path = project::save(&path, &part, is_new_name)?;
            Ok(Some((path, part)))
        });
    }

    fn start(
        &mut self,
        ctx: egui::Context,
        command: Command,
        work: impl FnOnce() -> Done + Send + 'static,
    ) {
        let sender = self.wait_for(command);
        thread::spawn(move || {
            let _repaint = RepaintOnDrop(ctx);
            let sender = sender;
            // Sending only fails if the app has closed.
            let _ = sender.send(work());
        });
    }

    fn wait_for(&mut self, command: Command) -> Sender<Done> {
        let (sender, receiver) = channel();
        self.work = Some((command, receiver));
        sender
    }

    /// Returns what was saved or opened once that is done, and which of them it was.
    pub fn check_work(&mut self) -> Option<(Command, Done)> {
        let (command, receiver) = self.work.as_ref()?;
        let done = match receiver.try_recv() {
            Ok(done) => done,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                Err("Saving or opening the project stopped unexpectedly.".to_owned())
            }
        };
        let command = *command;
        self.work = None;
        Some((command, done))
    }

    /// Asks what to do about changes before [`Self::next`], over the rest of the window.
    /// `is_free` is false while another file dialog may be open.
    pub fn ask(
        &self,
        ctx: &egui::Context,
        is_changed: bool,
        has_photo: bool,
        is_free: bool,
    ) -> Option<Answer> {
        let (title, before, without) = match &self.next {
            None => return None,
            Some(Next::Close) => (
                "Close the app?",
                "The part has changes that are not saved in a project.".to_owned(),
                "Close without saving",
            ),
            Some(Next::Use(file, _)) => (
                "Open the project?",
                format!(
                    "{} takes the place of the part in the window, which has changes that are not saved in a project.",
                    file_name(file)
                ),
                "Open without saving",
            ),
        };
        let mut answer = None;
        let is_cancelled = question(ctx, title, |ui| {
            ui.spacing_mut().item_spacing.y = 9.0;
            if is_changed {
                ui.label(before);
            }
            if has_photo {
                ui.label(
                    "The photo that is being checked will be lost. To keep its items, cancel this and add them to the shadow box first.",
                );
            }
            if !is_free {
                let waiting = "A file is still being saved or opened.";
                ui.label(RichText::new(waiting).color(theme::QUIET));
            }
            ui.horizontal_wrapped(|ui| {
                let size = egui::Vec2::ZERO;
                if is_changed && main_button(ui, is_free, "Save project", size).clicked() {
                    answer = Some(Answer::Save);
                }
                if ui.button(without).clicked() {
                    answer = Some(Answer::GoOn);
                }
            });
        });
        if is_cancelled {
            answer = Some(Answer::Cancel);
        }
        answer
    }
}

/// The name of a file without its folder.
fn file_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or(file.as_os_str());
    name.to_string_lossy().into_owned()
}

#[cfg(test)]
impl Projects {
    /// Waits for a project, or anything else that can come of saving or opening one.
    pub fn work_for_test(&mut self, command: Command) -> Sender<Done> {
        self.wait_for(command)
    }
}
