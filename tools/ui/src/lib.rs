// SPDX-License-Identifier: GPL-2.0-only
//! The app's screens (docs/agents/plan-goal6.md, S4), drawn with egui: a function of [`Shown`], a
//! copy of what the app knows, and of [`Screens`], which screen it is. A frame answers with at most
//! one [`Action`], which the app carries out. Nothing here waits, takes a lock or knows the engine.

mod list;
pub mod look;
mod model;
mod parts;
mod report;
mod settings;
mod status;
pub mod texts;
mod warning;

use std::mem::discriminant;
use std::sync::Arc;

pub use egui;
use egui::{CentralPanel, Context, FullOutput, Panel, RawInput, ScrollArea, Ui};

pub use model::{Action, Disk, Entry, Failure, Form, Line, List, Rescue, Shown, Warning, Weight};
use report::Report;
use warning::Answer;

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
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Screens {
    page: Page,
    form: Form,
    /// Shown over the page, which keeps its place.
    report: Option<Report>,
    /// How many reports were shown, as [`Self::opened`].
    reports: u64,
    warning: Option<Warning>,
    /// Since when it is drawn, on egui's clock; None if it was not on the screen yet.
    since: Option<f64>,
    /// The user has closed a warning: another one waits behind a button on the first screen.
    quiet: bool,
    /// The warnings that wait behind such buttons, one of each kind.
    later: Vec<Warning>,
    /// How many screens were opened, and how many warnings: egui keeps the place of what scrolls by
    /// name, and with a number in it nothing begins where an earlier one was left.
    opened: u64,
    warnings: u64,
    /// The first entry and the length of the list as it was last drawn.
    list: Option<(usize, usize)>,
}

impl Screens {
    /// The warning @which about a file that did not open over any screen, until one of its buttons is
    /// pressed. The one that allows such files takes the place of another, never the other way round:
    /// it has something to decide. None takes that of the one before a rescue, which the user has
    /// asked for. The one that has no place waits: a line on the first screen leads to it, the newest of
    /// each kind. Once the user has closed one, only that line does, until [`Self::resumed`] or
    /// [`Self::disk_opened`]: another app may try such files again and again.
    pub fn warn(&mut self, which: Warning) {
        match self.warning {
            _ if self.quiet => self.keep(which),
            Some(Warning::Rescue(_)) => self.keep(which),
            None => self.show(which),
            Some(now) if now == which => {}
            Some(now) if which == Warning::Unverified => {
                self.keep_older(now);
                self.show(which);
            }
            Some(_) => self.keep(which),
        }
    }

    /// The disk of [`Action::StartRescue`] could not have it any more: its warning again, which says so
    /// once the disk is gone from [`Shown::disks`].
    pub fn not_rescued(&mut self, open: u64) {
        self.show(Warning::Rescue(open));
    }

    fn show(&mut self, which: Warning) {
        self.warning = Some(which);
        self.warnings += 1;
        self.since = None;
    }

    /// @which behind the button on the first screen, in place of an earlier one of its kind.
    fn keep(&mut self, which: Warning) {
        let kind = discriminant(&which);
        self.later.retain(|other| discriminant(other) != kind);
        self.later.push(which);
    }

    /// The same of one that was on the screen: one of its kind that came meanwhile stays.
    fn keep_older(&mut self, which: Warning) {
        let kind = discriminant(&which);
        if self.later.iter().all(|other| discriminant(other) != kind) {
            self.later.push(which);
        }
    }

    /// The warning closed with nothing changed; whether there was one.
    fn close(&mut self) -> bool {
        let Some(which) = self.warning.take() else {
            return false;
        };
        // The one before a rescue has its button beside the disk.
        if !matches!(which, Warning::Rescue(_)) {
            self.quiet = true;
            self.keep_older(which);
        }
        true
    }

    /// The user is back in the app: the next warning comes over the screen again.
    pub fn resumed(&mut self) {
        self.quiet = false;
        self.not_seen();
    }

    /// A disk was opened anew, so that earlier warnings are no more of interest.
    pub fn disk_opened(&mut self) {
        self.quiet = false;
        self.later.clear();
    }

    /// What was drawn is not on the screen, or no more: a warning begins again to be seen.
    pub fn not_seen(&mut self) {
        self.since = None;
    }

    /// Since when a warning is on the screen, on egui's clock.
    pub fn warned_since(&self) -> Option<f64> {
        self.warning.and(self.since)
    }

    /// The answer to [`Action::Read`]: @text, the report of the kind @form, is shown until the user
    /// goes back to what was there before. It stays as it is, and is what the button there shares.
    pub fn read(&mut self, form: Form, text: Arc<str>) {
        self.reports += 1;
        self.report = Some(Report::new(form, text, self.reports));
    }

    /// The system's Back: the warning closed with nothing changed, else the report closed, else the
    /// first screen shown. Whether there was anything to go back from.
    pub fn back(&mut self) -> bool {
        self.close()
            || self.report.take().is_some()
            || std::mem::take(&mut self.page) != Page::Status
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

    /// The warning that is shown was answered: what is left for the app to do.
    fn answered(&mut self, answer: Answer) -> Option<Action> {
        let action = match answer {
            Answer::Rescue(open) => {
                self.close();
                self.show(Warning::Rescue(open));
                return None;
            }
            Answer::Do(action) => action,
        };
        if action == Action::CloseWarning {
            self.close();
            return Some(action);
        }
        if let Some(open) = self.warning.take().and_then(Warning::open) {
            // What else leads to this rescue: the user is there.
            self.later.retain(|other| other.open() != Some(open));
        }
        Some(action)
    }

    fn draw(&mut self, ui: &mut Ui, shown: &Shown) -> Option<Action> {
        if let Some(which) = self.warning {
            let number = self.warnings;
            let now = ui.input(|i| i.time);
            let since = *self.since.get_or_insert(now);
            let answer = page(ui, ("warning", number), |ui| {
                warning::draw(ui, shown, which, number, now - since)
            });
            return self.answered(answer?);
        }
        if shown.unverified_too {
            // Nothing is left to allow.
            self.later.retain(|which| *which != Warning::Unverified);
        }
        if let Some(report) = &mut self.report {
            let back = parts::back_bar(ui, texts::REPORT);
            let key = (texts::SHARE, report.number);
            let share = bottom_bar(ui, |ui| parts::button(ui, key, texts::SHARE));
            page(ui, ("report", report.number), |ui| report.draw(ui));
            let action = share.then(|| report.share());
            if back {
                self.report = None;
            }
            return action;
        }
        match self.page {
            Page::Status => {
                if parts::gear_bar(ui, texts::APP) {
                    self.open(Page::Settings);
                }
                let later = &self.later;
                let pressed = page(ui, "status", |ui| status::draw(ui, shown, later));
                pressed.and_then(|pressed| match pressed {
                    status::Pressed::Warning(which) => {
                        self.show(which);
                        None
                    }
                    status::Pressed::Do(action) => Some(action),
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

/// What stays at the bottom of a screen.
fn bottom_bar<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let panel = Panel::bottom("bottom bar").show(ui, |ui| parts::column(ui, add));
    panel.inner
}
