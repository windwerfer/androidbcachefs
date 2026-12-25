// SPDX-License-Identifier: GPL-2.0-only
//! The warnings about a file that did not open, and the one before a rescue: each a screen of its own, so
//! that its text has room.

use std::time::Duration;

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, button_if, text, title};
use crate::{Action, Rescue, Shown, Warning, texts};

/// So many seconds a warning is on the screen before it can be answered with what has an effect: a tap
/// meant for what was there before must not do that.
const LOOK_FIRST: f64 = 1.0;

/// How a warning was answered.
pub(crate) enum Answer {
    Do(Action),
    /// The warning before the rescue of the disk with this [`Rescue::open`] is to be shown.
    Rescue(u64),
}

/// The warning @which, the one with this @number since the app began, drawn since @age seconds.
pub(crate) fn draw(
    ui: &mut Ui,
    shown: &Shown,
    which: Warning,
    number: u64,
    age: f64,
) -> Option<Answer> {
    let can_rescue = rescues(shown).next().is_some();
    match which {
        Warning::Unverified => {
            words(ui, texts::WARNING, texts::WARNING_IS);
            let allow = Action::SetUnverifiedToo(true);
            guarded(ui, texts::OPEN_ANYWAY, number, age, allow)
        }
        Warning::Unchecked => {
            let is = if can_rescue {
                texts::UNCHECKED_RESCUE
            } else {
                texts::UNCHECKED_IS
            };
            words(ui, texts::WARNING, is);
            offers(ui, shown, number)
        }
        Warning::Damaged => {
            let is = if can_rescue {
                texts::NOT_WHOLE_RESCUE
            } else {
                texts::NOT_WHOLE_IS
            };
            words(ui, texts::NOT_WHOLE, is);
            offers(ui, shown, number)
        }
        Warning::Rescue(open) => match rescues(shown).find(|(_, rescue)| rescue.open == open) {
            Some((name, rescue)) => {
                words(ui, &texts::rescue_of(name), texts::RESCUE_IS);
                let start = Action::StartRescue {
                    open,
                    root: rescue.root.clone(),
                };
                guarded(ui, texts::SHOW_RESCUED, number, age, start)
            }
            None => {
                words(ui, texts::RESCUE, texts::RESCUE_GONE);
                close(ui, number)
            }
        },
    }
}

fn words(ui: &mut Ui, name: &str, is: &str) {
    title(ui, name);
    ui.add_space(GAP);
    text(ui, is);
    ui.add_space(GAP);
}

/// A button @name for @action, which has to be looked at first, and one that changes nothing.
fn guarded(ui: &mut Ui, name: &str, number: u64, age: f64, action: Action) -> Option<Answer> {
    let left = LOOK_FIRST - age;
    if left > 0.0 {
        let left = Duration::from_secs_f64(left.min(LOOK_FIRST));
        ui.ctx().request_repaint_after(left);
    }
    let pressed = button_if(ui, left <= 0.0, (name, number), name);
    let cancel = button(ui, (texts::CANCEL, number), texts::CANCEL);
    if pressed {
        Some(Answer::Do(action))
    } else {
        cancel.then_some(Answer::Do(Action::CloseWarning))
    }
}

fn close(ui: &mut Ui, number: u64) -> Option<Answer> {
    let pressed = button(ui, (texts::CLOSE, number), texts::CLOSE);
    pressed.then_some(Answer::Do(Action::CloseWarning))
}

/// The disks that can have the rescue, by name.
fn rescues(shown: &Shown) -> impl Iterator<Item = (&str, &Rescue)> {
    let disks = shown.disks.iter();
    disks.filter_map(|disk| Some((disk.name.as_str(), disk.rescue.as_ref()?)))
}

/// A button to the rescue of each disk that can have it, as nobody knows here which one the file is on; by
/// name if there are several. And one that changes nothing.
fn offers(ui: &mut Ui, shown: &Shown, number: u64) -> Option<Answer> {
    let several = rescues(shown).count() > 1;
    let mut answer = None;
    for (name, rescue) in rescues(shown) {
        let does = if rescue.on.is_some() {
            texts::SHOW_RESCUED
        } else {
            texts::RESCUE
        };
        let label = if several {
            texts::of_disk(does, name)
        } else {
            does.to_string()
        };
        if button(ui, (does, number, rescue.open), &label) {
            answer = Some(match rescue.on {
                Some(_) => Answer::Do(Action::OpenFiles(rescue.root.clone())),
                None => Answer::Rescue(rescue.open),
            });
        }
    }
    let close = close(ui, number);
    answer.or(close)
}
