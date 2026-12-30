//! Questions, messages and the system's file dialogs.
//!
//! Questions and messages are drawn in our own window: `rfd` needs the program zenity for
//! them, and without it every question counts as cancelled, so the window never closed.
//! Tests never open a real file dialog.

use std::path::PathBuf;

use eframe::egui::{self, Align2, Vec2};

use super::panels::{self, default_button, enter_pressed, keep_keyboard};
use super::{APP_NAME, Dialog, PaintApp};
use crate::recovery::Leftover;

#[cfg(not(test))]
pub use real::{what_to_open, where_to_save};
#[cfg(test)]
pub use scripted::{what_to_open, where_to_save};

/// What to do once the open picture may be given up.
pub(super) enum Next {
    Close,
    New,
    PickFile,
    Open(PathBuf),
    Recover(Leftover),
}

/// What a question is about. Saving can be a step on the way to something else.
pub(super) enum About {
    Unsaved(Next),
    /// The file is there already, under a name the file dialog didn't ask about.
    Replace(PathBuf, Option<Next>),
    /// Saving to this file loses something.
    Overwrite(PathBuf, Option<Next>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    Yes,
    No,
    Cancel,
}

pub(super) struct Question {
    pub text: String,
    about: About,
}

impl PaintApp {
    /// Shows a message until it's clicked away.
    pub(super) fn tell(&mut self, message: impl Into<String>) {
        self.messages.push_back(message.into());
    }

    pub(super) fn ask(&mut self, text: String, about: About) {
        self.question = Some(Question { text, about });
    }

    pub(super) fn is_asking(&self) -> bool {
        self.question.is_some() || !self.messages.is_empty()
    }

    /// Goes on with `next`, but asks about unsaved changes first.
    pub(super) fn leave(&mut self, next: Next) {
        if self.question.is_some() {
            return; // one thing at a time
        }
        self.session.settle();
        if !self.session.is_modified() {
            self.go_on(next);
            return;
        }
        let name = self.display_name();
        let text = if self.session.only_layers_unsaved() {
            format!(
                "{name} is saved, but with its layers merged. Do you also want to save a paintero project that keeps the layers?"
            )
        } else {
            format!("Do you want to save changes to {name}?")
        };
        self.ask(text, About::Unsaved(next));
    }

    fn go_on(&mut self, next: Next) {
        match next {
            Next::Close => self.allow_close = true,
            Next::New => {
                let (w, h) = (self.session.doc.width(), self.session.doc.height());
                self.dialog = Some(Dialog::New {
                    w,
                    h,
                    see_through: false,
                });
            }
            Next::PickFile => {
                if let Some(path) = what_to_open(self.usual_folder().as_deref()) {
                    self.open_path(&path);
                }
            }
            Next::Open(path) => self.open_path(&path),
            Next::Recover(found) => self.recover(found),
        }
    }

    /// Does what was chosen in the open question.
    pub(super) fn answer(&mut self, answer: Answer) {
        let Some(Question { about, .. }) = self.question.take() else {
            return;
        };
        match (about, answer) {
            (_, Answer::Cancel) => {}
            (About::Unsaved(next), Answer::Yes) => {
                if self.session.only_layers_unsaved() {
                    self.save_as(Some(next));
                } else {
                    self.save(Some(next));
                }
            }
            (About::Unsaved(next), Answer::No) => self.go_on(next),
            (About::Replace(path, next), Answer::Yes) => {
                self.save_chosen(path, next);
            }
            (About::Overwrite(path, next), Answer::Yes) => {
                self.write_to(path, next);
            }
            (About::Replace(_, next) | About::Overwrite(_, next), Answer::No) => {
                self.save_as(next);
            }
        }
    }

    /// Draws the first message, or else the question. Dialogs wait until it's gone.
    pub(super) fn ask_window(&mut self, ctx: &egui::Context) {
        let message = self.messages.front();
        let Some(text) = message.or(self.question.as_ref().map(|q| &q.text)) else {
            return;
        };
        let about = match &self.question {
            Some(q) if message.is_none() => Some(&q.about),
            _ => None,
        };
        let mut chosen = None;
        egui::Window::new(APP_NAME)
            .id(egui::Id::unique("question"))
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(text);
                ui.add_space(8.0);
                // The first button is also for Enter, so it never loses anything.
                let buttons: &[(&str, Answer)] = match about {
                    None => &[("OK", Answer::Cancel)],
                    Some(About::Unsaved(_)) => &[
                        ("Save", Answer::Yes),
                        ("Don't save", Answer::No),
                        ("Cancel", Answer::Cancel),
                    ],
                    Some(About::Replace(..)) => &[
                        ("Other name…", Answer::No),
                        ("Replace", Answer::Yes),
                        ("Cancel", Answer::Cancel),
                    ],
                    Some(About::Overwrite(..)) => &[
                        ("Other name…", Answer::No),
                        ("Save anyway", Answer::Yes),
                        ("Cancel", Answer::Cancel),
                    ],
                };
                ui.horizontal(|ui| {
                    let enter = enter_pressed(ui);
                    for (i, &(name, answer)) in buttons.iter().enumerate() {
                        let clicked = match i {
                            0 => default_button(ui, name).clicked() || enter,
                            _ => ui.button(name).clicked(),
                        };
                        if clicked {
                            chosen = Some(answer);
                        }
                    }
                });
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    chosen = Some(Answer::Cancel);
                }
                keep_keyboard(ui, 0);
            });
        let Some(answer) = chosen else { return };
        // The next question starts at its own first button.
        panels::release_keyboard(ctx);
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        ctx.request_repaint();
        if self.messages.pop_front().is_some() {
            return;
        }
        self.guard("answer", |app| app.answer(answer));
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg_attr(test, expect(dead_code, reason = "tests never open a real dialog"))]
mod real {
    use std::path::{Path, PathBuf};

    use rfd::FileDialog;

    fn files(folder: Option<&Path>) -> FileDialog {
        match folder {
            Some(folder) => FileDialog::new().set_directory(folder),
            None => FileDialog::new(),
        }
    }

    pub fn what_to_open(folder: Option<&Path>) -> Option<PathBuf> {
        files(folder)
            .add_filter(
                "Pictures",
                &[
                    "png",
                    "jpg",
                    "jpeg",
                    "webp",
                    "bmp",
                    "gif",
                    "paintero",
                    "paintrust",
                ],
            )
            .add_filter("paintero project", &["paintero", "paintrust"])
            .add_filter("All files", &["*"])
            .pick_file()
    }

    pub fn where_to_save(folder: Option<&Path>, name: &str) -> Option<PathBuf> {
        files(folder)
            .add_filter("PNG", &["png"])
            .add_filter("paintero project (keeps layers)", &["paintero"])
            .add_filter("JPEG", &["jpg", "jpeg"])
            .add_filter("WebP", &["webp"])
            .add_filter("Bitmap", &["bmp"])
            .add_filter("GIF", &["gif"])
            .set_file_name(name)
            .save_file()
    }
}

#[cfg(test)]
pub mod scripted {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};

    thread_local! {
        /// What the file dialogs will answer.
        pub static PLACES: RefCell<VecDeque<PathBuf>> = RefCell::default();
        /// The name that was suggested last.
        pub static SUGGESTED: RefCell<String> = RefCell::default();
    }

    pub fn what_to_open(_: Option<&Path>) -> Option<PathBuf> {
        PLACES.with_borrow_mut(VecDeque::pop_front)
    }

    pub fn where_to_save(_: Option<&Path>, name: &str) -> Option<PathBuf> {
        SUGGESTED.set(name.to_owned());
        PLACES.with_borrow_mut(VecDeque::pop_front)
    }
}
