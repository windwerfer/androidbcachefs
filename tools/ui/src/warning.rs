// SPDX-License-Identifier: GPL-2.0-only
//! The warnings about a file that did not open, and the one before a rescue: each a screen of its own, so
//! that its text has room.

use std::time::Duration;

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, button_if, text, title};
use crate::{Action, Disk, Rescue, Shown, Warning, texts};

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
    let offer = which.open().and_then(|open| offer_of(shown, open));
    match which {
        Warning::Unverified => {
            words(ui, texts::WARNING, texts::WARNING_IS);
            let allow = Action::SetUnverifiedToo(true);
            guarded(ui, texts::OPEN_ANYWAY, number, age, allow)
        }
        Warning::Unchecked(_) => {
            let is = match offer {
                Some(_) => texts::UNCHECKED_RESCUE,
                None => texts::UNCHECKED_IS,
            };
            words(ui, texts::WARNING, is);
            leave(ui, shown, offer, number)
        }
        Warning::Damaged(_) => {
            let is = match offer {
                Some(_) => texts::NOT_WHOLE_RESCUE,
                None => texts::NOT_WHOLE_IS,
            };
            words(ui, texts::NOT_WHOLE, is);
            leave(ui, shown, offer, number)
        }
        Warning::Rescue(open) => match offer {
            Some((disk, rescue)) => {
                let name = texts::rescue_of(&called(shown, disk));
                words(ui, &name, texts::RESCUE_IS);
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

/// The disk whose open has the number @open, if it can have the rescue.
fn offer_of(shown: &Shown, open: u64) -> Option<(&Disk, &Rescue)> {
    let mut offers = shown
        .disks
        .iter()
        .filter_map(|disk| Some((disk, disk.rescue.as_ref()?)));
    offers.find(|(_, rescue)| rescue.open == open)
}

/// The disks whose files can be reached: the others are only still listed.
fn reached(shown: &Shown) -> impl Iterator<Item = &Disk> {
    shown.disks.iter().filter(|disk| disk.root.is_some())
}

/// The name of @disk, with its place if another one has the same name.
fn called(shown: &Shown, disk: &Disk) -> String {
    let same = reached(shown).filter(|other| other.name == disk.name);
    if same.count() > 1 {
        texts::with_place(&disk.name, &disk.place)
    } else {
        disk.name.clone()
    }
}

/// A button to the rescue of the file's disk, if there is an @offer; it names the disk where there are
/// several. And one that changes nothing.
fn leave(
    ui: &mut Ui,
    shown: &Shown,
    offer: Option<(&Disk, &Rescue)>,
    number: u64,
) -> Option<Answer> {
    let mut answer = None;
    if let Some((disk, rescue)) = offer {
        let does = if rescue.on.is_some() {
            texts::SHOW_RESCUED
        } else {
            texts::RESCUE
        };
        let label = if reached(shown).count() > 1 {
            texts::of_disk(does, &called(shown, disk))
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
