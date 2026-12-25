// SPDX-License-Identifier: GPL-2.0-only
//! The warning about a file that cannot be verified, a screen of its own, so that its text has
//! room.

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, text, title};
use crate::{Action, texts};

pub(crate) fn draw(ui: &mut Ui) -> Option<Action> {
    title(ui, texts::WARNING);
    ui.add_space(GAP);
    text(ui, texts::WARNING_IS);
    ui.add_space(GAP);
    let anyway = button(ui, texts::OPEN_ANYWAY);
    let cancel = button(ui, texts::CANCEL);
    if anyway {
        Some(Action::SetUnverifiedToo(true))
    } else {
        cancel.then_some(Action::CloseWarning)
    }
}
