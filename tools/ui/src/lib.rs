// SPDX-License-Identifier: GPL-2.0-only
//! The app's screens (docs/agents/plan-goal6.md, S4), drawn with egui: a function of [`Shown`], a
//! copy of what the app knows, and of [`Screens`], which screen it is. A frame answers with at most
//! one [`Action`], which the app carries out. Nothing here waits, takes a lock or knows the engine.

mod list;
pub mod look;
mod model;
mod parts;
mod settings;
mod status;
pub mod texts;
mod warning;

pub use egui;
use egui::{CentralPanel, Context, FullOutput, Panel, RawInput, ScrollArea, Ui};

pub use model::{Action, Disk, Entry, Failure, Form, Line, List, Shown, Warning, Weight};

/// The most entries of a [`List`] on one page of it.
pub const PAGE: usize = 50;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Status,
    Settings,
    /// The list with this number, from this entry on.
    List(u64, usize),
}

/// Which screen is open, and what was chosen on it but not told to the app yet.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screens {
    page: Page,
    form: Form,
    warning: Option<Warning>,
    /// How many screens were opened, and how many warnings: egui keeps the place of what scrolls by
    /// name, and with a number in it nothing begins where an earlier one was left.
    opened: u64,
    warnings: u64,
    /// The first entry and the length of the list as it was last drawn.
    list: Option<(usize, usize)>,
}

impl Screens {
    /// The warning @which about a file that cannot be verified over any screen, until one of its
    /// buttons is pressed. The one that allows such files takes the place of the other, never the
    /// other way round: it has something to decide.
    pub fn warn_unverified(&mut self, which: Warning) {
        if self.warning != Some(which) && self.warning != Some(Warning::Unverified) {
            self.warning = Some(which);
            self.warnings += 1;
        }
    }

    /// The system's Back: the warning closed with nothing changed, else the first screen shown.
    /// Whether there was anything to go back from.
    pub fn back(&mut self) -> bool {
        self.warning.take().is_some() || std::mem::take(&mut self.page) != Page::Status
    }

    /// @page from its top on; only the first screen keeps its place.
    fn open(&mut self, page: Page) {
        self.page = page;
        self.opened += 1;
        self.list = None;
    }

    /// Follows the list that is open to what the app now has of it: a longer one keeps its place,
    /// one that is shorter or shows another part is another list to the user, and begins at its
    /// top.
    fn follow(&mut self, list: u64, wanted: usize, now: Option<&List>) {
        let now = now.map(|now| (now.first, now.total));
        if let (Some((first, total)), Some((first_then, total_then))) = (now, self.list)
            && (first != first_then || total < total_then)
        {
            self.opened += 1;
        }
        self.list = now;
        if let Some((first, total)) = now
            && total <= wanted
        {
            self.page = Page::List(list, first);
        }
    }

    /// The list that is open, for [`Shown::list`], and the first of the [`PAGE`] entries that are
    /// on the screen.
    pub fn wanted(&self) -> Option<(u64, usize)> {
        match self.page {
            Page::List(list, first) => Some((list, first)),
            Page::Status | Page::Settings => None,
        }
    }

    /// One frame on @ctx, which [`look::set_font`] gave a font: what to paint, and what the user
    /// asked for with it.
    pub fn frame(
        &mut self,
        ctx: &Context,
        input: RawInput,
        shown: &Shown,
    ) -> (FullOutput, Option<Action>) {
        look::apply(ctx, shown.text_scale, shown.appearance);
        let mut action = None;
        // egui may draw a frame twice to lay it out: the press is in one of them only.
        let output = ctx.run_ui(input, |ui| {
            let before = self.clone();
            let asked = self.draw(ui, shown);
            if asked.is_some() || *self != before {
                ui.ctx().request_repaint();
            }
            action = action.take().or(asked);
            if let Some(after) = shown.again_in {
                ui.ctx().request_repaint_after(after);
            }
        });
        (output, action)
    }

    fn draw(&mut self, ui: &mut Ui, shown: &Shown) -> Option<Action> {
        if let Some(which) = self.warning {
            let number = self.warnings;
            let action = page(ui, ("warning", number), |ui| {
                warning::draw(ui, which, number)
            });
            if action.is_some() {
                self.warning = None;
            }
            return action;
        }
        match self.page {
            Page::Status => {
                if parts::gear_bar(ui, texts::APP) {
                    self.open(Page::Settings);
                }
                page(ui, "status", |ui| status::draw(ui, shown)).and_then(|pressed| match pressed {
                    status::Pressed::Files(root) => Some(Action::OpenFiles(root)),
                    status::Pressed::List(list) => {
                        self.open(Page::List(list, 0));
                        None
                    }
                })
            }
            Page::Settings => {
                if parts::back_bar(ui, texts::SETTINGS) {
                    self.page = Page::Status;
                }
                page(ui, ("settings", self.opened), |ui| {
                    settings::draw(ui, shown, &mut self.form)
                })
            }
            Page::List(list, first) => {
                self.follow(list, first, shown.list.as_ref());
                if parts::back_bar(ui, texts::LIST) {
                    self.page = Page::Status;
                }
                let turned = page(ui, ("list", self.opened), |ui| {
                    list::draw(ui, list, shown.list.as_ref())
                });
                if let Some(first) = turned {
                    self.open(Page::List(list, first));
                }
                None
            }
        }
    }
}

/// The part of a screen below its bar: @add in a column that scrolls, its place kept under @salt.
fn page<R>(ui: &mut Ui, salt: impl egui::AsIdSalt, add: impl FnOnce(&mut Ui) -> R) -> R {
    let panel = CentralPanel::default().show(ui, |ui| {
        let area = ScrollArea::vertical().id_salt(salt).auto_shrink(false);
        area.show(ui, |ui| parts::column(ui, add)).inner
    });
    panel.inner
}

/// The bar at the top of a screen.
fn bar<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let panel = Panel::top("bar").show(ui, |ui| parts::column(ui, add));
    panel.inner
}
