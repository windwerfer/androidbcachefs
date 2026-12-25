// SPDX-License-Identifier: GPL-2.0-only
//! The files and folders of a disk that were refused or not completely read, a page of them at a
//! time.

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, line, small, text, title};
use crate::status::counts;
use crate::{List, PAGE, texts};

/// The first entry of the page that a button asks for.
pub(crate) fn draw(ui: &mut Ui, list: Option<&List>) -> Option<usize> {
    let Some(list) = list else {
        text(ui, texts::LIST_GONE);
        return None;
    };
    title(ui, &list.of);
    small(ui, texts::LIST_IS);
    if list.entries.is_empty() {
        text(ui, texts::LIST_EMPTY);
        return None;
    }
    counts(ui, &list.counts);
    ui.add_space(GAP);
    let end = list.first + list.entries.len();
    small(ui, &texts::part_of(list.first + 1, end, list.total));
    for entry in &list.entries {
        ui.separator();
        text(ui, entry.name.as_str());
        line(ui, &entry.wrong);
        if let Some(folder) = &entry.folder {
            small(ui, folder);
        }
    }
    ui.separator();
    let mut turned = None;
    if end < list.total && button(ui, texts::LATER) {
        turned = Some(end);
    }
    if list.first > 0 && button(ui, texts::EARLIER) {
        turned = Some(list.first.saturating_sub(PAGE));
    }
    turned
}
