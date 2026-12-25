// SPDX-License-Identifier: GPL-2.0-only
//! The warning about a file that cannot be verified, a screen of its own, so that its text has
//! room.

use std::time::Duration;

use egui::Ui;

use crate::look::GAP;
use crate::parts::{button, button_if, text, title};
use crate::{Action, Warning, texts};

/// So many seconds a warning is on the screen before it can be answered with what stays for good: a tap
/// meant for what was there before must not do that.
const LOOK_FIRST: f64 = 1.0;

/// The warning @which, the one with this @number since the app began, drawn since @age seconds.
pub(crate) fn draw(ui: &mut Ui, which: Warning, number: u64, age: f64) -> Option<Action> {
    title(ui, texts::WARNING);
    ui.add_space(GAP);
    let is = match which {
        Warning::Unverified => texts::WARNING_IS,
        Warning::Unchecked => texts::UNCHECKED_IS,
    };
    text(ui, is);
    ui.add_space(GAP);
    match which {
        Warning::Unverified => {
            let left = LOOK_FIRST - age;
            if left > 0.0 {
                let left = Duration::from_secs_f64(left.min(LOOK_FIRST));
                ui.ctx().request_repaint_after(left);
            }
            let name = texts::OPEN_ANYWAY;
            let anyway = button_if(ui, left <= 0.0, (name, number), name);
            let cancel = button(ui, (texts::CANCEL, number), texts::CANCEL);
            if anyway {
                Some(Action::SetUnverifiedToo(true))
            } else {
                cancel.then_some(Action::CloseWarning)
            }
        }
        Warning::Unchecked => {
            button(ui, (texts::CLOSE, number), texts::CLOSE).then_some(Action::CloseWarning)
        }
    }
}
