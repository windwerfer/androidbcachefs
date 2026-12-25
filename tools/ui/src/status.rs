// SPDX-License-Identifier: GPL-2.0-only
//! The first screen: every disk and what is known of it.

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, card, line, small, text, title, unsaved};
use crate::{Disk, Line, Shown, Warning, Weight, texts};

/// What was pressed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Pressed {
    /// The button to open the root with this id in the file browser.
    Files(String),
    /// The button to the list with this number.
    List(u64),
    /// The button to this warning.
    Warning(Warning),
}

/// @later: a warning that waits.
pub(crate) fn draw(ui: &mut Ui, shown: &Shown, later: Option<Warning>) -> Option<Pressed> {
    if let Some(why) = &shown.stopped {
        card(ui, |ui| text(ui, why.as_str()));
        ui.add_space(GAP);
    }
    unsaved(ui, shown.unsaved);
    let mut pressed = later.filter(|_| refused(ui)).map(Pressed::Warning);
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

/// That a file was refused, with a button to the warning; whether it was pressed.
fn refused(ui: &mut Ui) -> bool {
    let told = Line {
        weight: Weight::Attention,
        text: texts::REFUSED.into(),
    };
    let pressed = card(ui, |ui| {
        line(ui, &told);
        button(ui, texts::ABOUT_REFUSED, texts::ABOUT_REFUSED)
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
        pressed = Some(Pressed::Files(root.clone()));
    }
    pressed
}

/// The numbers of files met so far, those of each kind on a line of their own.
pub(crate) fn counts(ui: &mut Ui, counts: &[String]) {
    text(ui, format!("{}:", texts::SO_FAR));
    for count in counts {
        text(ui, count.as_str());
    }
}
