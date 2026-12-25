// SPDX-License-Identifier: GPL-2.0-only
//! The first screen: every disk and what is known of it.

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, card, check_box, line, small, text, title, unsaved};
use crate::{Action, Disk, Line, Rescue, Shown, Warning, Weight, texts};

/// What was pressed here.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Pressed {
    /// What the app does.
    Do(Action),
    /// The button to the list with this number.
    List(u64),
    /// The button to this warning.
    Warning(Warning),
}

/// @later: the warnings that wait.
pub(crate) fn draw(ui: &mut Ui, shown: &Shown, later: &[Warning]) -> Option<Pressed> {
    if let Some(why) = &shown.stopped {
        card(ui, |ui| text(ui, why.as_str()));
        ui.add_space(GAP);
    }
    unsaved(ui, shown.unsaved);
    let mut pressed = None;
    for which in to_tell(later) {
        if refused(ui, which) {
            pressed = Some(Pressed::Warning(which));
        }
    }
    for device in &shown.opening {
        card(ui, |ui| text(ui, texts::opening(device)));
        ui.add_space(GAP);
    }
    if shown.idle {
        card(ui, |ui| text(ui, texts::NO_DISK));
        ui.add_space(GAP);
    }
    for one in &shown.disks {
        pressed = pressed.or(card(ui, |ui| disk(ui, one)));
        ui.add_space(GAP);
    }
    if let Some(failure) = &shown.failure {
        card(ui, |ui| {
            title(ui, texts::LAST_FAILURE);
            text(ui, failure.why.as_str());
            small(ui, &failure.device);
        });
    }
    pressed
}

/// Those of @later with a line of their own: of the two about files that cannot be verified, which have the
/// same line, the one with something to decide.
fn to_tell(later: &[Warning]) -> impl Iterator<Item = Warning> {
    let first = |is: fn(&Warning) -> bool| later.iter().copied().find(is);
    let unverified = first(|which| *which == Warning::Unverified)
        .or_else(|| first(|which| matches!(which, Warning::Unchecked(_))));
    let damaged = first(|which| matches!(which, Warning::Damaged(_)));
    unverified.into_iter().chain(damaged)
}

/// That a file was refused, with a button to the warning @which; whether it was pressed.
fn refused(ui: &mut Ui, which: Warning) -> bool {
    let is = match which {
        Warning::Unverified | Warning::Unchecked(_) => texts::REFUSED,
        Warning::Damaged(_) | Warning::Rescue(_) => texts::REFUSED_NOT_WHOLE,
    };
    let told = Line {
        weight: Weight::Attention,
        text: is.into(),
    };
    let pressed = card(ui, |ui| {
        line(ui, &told);
        button(ui, (texts::ABOUT_REFUSED, is), texts::ABOUT_REFUSED)
    });
    ui.add_space(GAP);
    pressed
}

fn disk(ui: &mut Ui, disk: &Disk) -> Option<Pressed> {
    title(ui, &disk.name);
    small(ui, &disk.place);
    text(ui, disk.access.as_str());
    for one in &disk.lines {
        line(ui, one);
    }
    if !disk.counts.is_empty() {
        ui.add_space(GAP / 2.0);
        counts(ui, &disk.counts);
    }
    let mut pressed = None;
    if let Some(list) = disk.list
        && button(ui, (texts::SHOW_LIST, &disk.key), texts::SHOW_LIST)
    {
        pressed = Some(Pressed::List(list));
    }
    if let Some(root) = &disk.root
        && button(ui, (texts::OPEN_FILES, &disk.key), texts::OPEN_FILES)
    {
        pressed = Some(Pressed::Do(Action::OpenFiles(root.clone())));
    }
    if let Some(of) = &disk.rescue {
        pressed = pressed.or(rescue(ui, of, &disk.name));
    }
    pressed
}

/// The way to the rescue of the disk @name, or that it is on and what can be done with it.
fn rescue(ui: &mut Ui, rescue: &Rescue, name: &str) -> Option<Pressed> {
    let open = rescue.open;
    let Some(all) = rescue.on else {
        let pressed = button(ui, (texts::RESCUE, open), texts::RESCUE);
        return pressed.then_some(Pressed::Warning(Warning::Rescue(open)));
    };
    ui.add_space(GAP / 2.0);
    text(ui, texts::rescue_is_on(name, all));
    let mut asked = None;
    if check_box(ui, (texts::ALL_FILES, open), all, texts::ALL_FILES) {
        asked = Some(Action::RescueAll { open, all: !all });
    }
    if button(ui, (texts::SHOW_RESCUED, open), texts::SHOW_RESCUED) {
        asked = Some(Action::OpenFiles(rescue.root.clone()));
    }
    if button(ui, (texts::END_RESCUE, open), texts::END_RESCUE) {
        asked = Some(Action::EndRescue(open));
    }
    asked.map(Pressed::Do)
}

/// The numbers of files met so far, those of each kind on a line of their own.
pub(crate) fn counts(ui: &mut Ui, counts: &[String]) {
    text(ui, format!("{}:", texts::SO_FAR));
    for count in counts {
        text(ui, count.as_str());
    }
}
