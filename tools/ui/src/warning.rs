// SPDX-License-Identifier: GPL-2.0-only
//! The warning about a file that cannot be verified, a screen of its own, so that its text has
//! room.

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, text, title};
use crate::{Action, Warning, texts};

/// The warning @which, the one with this @number since the app began.
pub(crate) fn draw(ui: &mut Ui, which: Warning, number: u64) -> Option<Action> {
    title(ui, texts::WARNING);
    ui.add_space(GAP);
    let is = match which {
        Warning::Unverified => texts::WARNING_IS,
        Warning::Unchecked => texts::UNCHECKED_IS,
    };
    text(ui, is);
    ui.add_space(GAP);
    let mut pressed = |name: &str| button(ui, (name, number), name);
    match which {
        Warning::Unverified => {
            let anyway = pressed(texts::OPEN_ANYWAY);
            let cancel = pressed(texts::CANCEL);
            if anyway {
                Some(Action::SetUnverifiedToo(true))
            } else {
                cancel.then_some(Action::CloseWarning)
            }
        }
        Warning::Unchecked => pressed(texts::CLOSE).then_some(Action::CloseWarning),
    }
}
