// SPDX-License-Identifier: GPL-2.0-only
//! From a [`Snapshot`] to the screens of tools/ui: what they show, in the words of `state`, and the
//! settings until they are stored (plan-goal6 S6). Makes no call of the engine; nothing is locked
//! while it draws.

use abfs_android_glue::one_line;
use abfs_fs_read::DoubtKind;
use abfs_ui::egui::{Context, FullOutput, RawInput, ThemePreference};
use abfs_ui::{Action, Line, PAGE, Screens, Shown, Weight, texts};

use crate::losses::{Counts, Entry, Losses, What};
use crate::report;
use crate::state::{Access, Disk, DiskState, Snapshot};

impl From<abfs_ui::Form> for report::Form {
    fn from(form: abfs_ui::Form) -> report::Form {
        match form {
            abfs_ui::Form::Default => report::Form::Default,
            abfs_ui::Form::Full => report::Form::Full,
        }
    }
}

/// The app's screen, from one frame to the next.
pub struct Screen {
    screens: Screens,
    /// The option "Open unverified files too".
    unverified_too: bool,
    appearance: ThemePreference,
    versions: Vec<String>,
    /// The list that is open, as it was when its counts were these.
    list: Option<(u64, Counts, Losses)>,
}

impl Default for Screen {
    fn default() -> Screen {
        Screen {
            screens: Screens::default(),
            unverified_too: false,
            appearance: ThemePreference::default(),
            versions: report::versions(),
            list: None,
        }
    }
}

impl Screen {
    /// The warning about a file that cannot be verified, until the user answers it.
    pub fn warn_unverified(&mut self) {
        self.screens.warn_unverified();
    }

    /// One frame of @snapshot with text of the size @text_scale, and what the user asked for with
    /// it; a setting is changed already then. @losses copies a list ([`crate::api::losses`]): asked
    /// for when one is opened, and again when its counts changed.
    pub fn frame(
        &mut self,
        ctx: &Context,
        input: RawInput,
        text_scale: f32,
        snapshot: &Snapshot,
        losses: impl FnOnce(u64) -> Option<Losses>,
    ) -> (FullOutput, Option<Action>) {
        let disks: Vec<Disk> = snapshot
            .disks
            .iter()
            .cloned()
            .chain(snapshot.others())
            .collect();
        let shown = Shown {
            stopped: snapshot.stopped.as_deref().map(one_line),
            opening: snapshot.opening.iter().map(|d| one_line(d)).collect(),
            idle: snapshot.is_idle(),
            failure: snapshot
                .other_failure()
                .map(|(why, device)| abfs_ui::Failure {
                    why: one_line(why),
                    device: one_line(device),
                }),
            list: self.page(&disks, losses),
            disks: disks
                .iter()
                .map(|disk| shown_disk(disk, snapshot.stopped.is_some()))
                .collect(),
            unverified_too: self.unverified_too,
            appearance: self.appearance,
            text_scale,
            versions: self.versions.clone(),
        };
        let (output, action) = self.screens.frame(ctx, input, &shown);
        match action {
            Some(Action::SetUnverifiedToo(on)) => self.unverified_too = on,
            Some(Action::SetAppearance(appearance)) => self.appearance = appearance,
            Some(Action::OpenFiles(_) | Action::Share(_) | Action::CloseWarning) | None => {}
        }
        (output, action)
    }

    /// The part of the list that the screen wants, of one of @disks.
    fn page(
        &mut self,
        disks: &[Disk],
        losses: impl FnOnce(u64) -> Option<Losses>,
    ) -> Option<abfs_ui::List> {
        let Some((wanted, first)) = self.screens.wanted() else {
            self.list = None;
            return None;
        };
        let of = |disk: &&Disk| disk.listed.is_some_and(|l| l.list == wanted);
        let disk = disks.iter().find(of)?;
        let counts = disk.listed?.counts;
        let is_kept = |(id, then, _): &(u64, Counts, Losses)| *id == wanted && *then == counts;
        if !self.list.as_ref().is_some_and(is_kept) {
            self.list = losses(wanted).map(|losses| (wanted, counts, losses));
        }
        let (_, _, losses) = self.list.as_ref()?;
        let total = losses.entries.len();
        // The list of a disk that was opened anew can be shorter than the place on the screen.
        let first = if first < total { first } else { 0 };
        let entries = losses.entries.iter().skip(first).take(PAGE);
        Some(abfs_ui::List {
            of: one_line(&disk.title),
            counts: losses.counts.parts(),
            total,
            first,
            entries: entries.map(shown_entry).collect(),
        })
    }
}

fn weight(state: DiskState) -> Weight {
    match state {
        DiskState::NoDamageRecorded => Weight::Plain,
        DiskState::CheckDue | DiskState::Unread => Weight::Attention,
        DiskState::DamageRecorded | DiskState::DamageFound => Weight::Damage,
    }
}

/// @disk for the screen; @stopped: no call to the engine can open it any more.
fn shown_disk(disk: &Disk, stopped: bool) -> abfs_ui::Disk {
    let state = disk.state_text().map(|text| Line {
        weight: weight(disk.known()),
        text: text.into(),
    });
    let note = disk.note().map(|text| Line {
        weight: Weight::Attention,
        text: text.into(),
    });
    let listed = disk.listed.filter(|l| l.counts.any());
    abfs_ui::Disk {
        name: one_line(&disk.title),
        place: one_line(&texts::place(&disk.root_id, &disk.device)),
        access: one_line(&disk.access_text(stopped)),
        lines: state.into_iter().chain(note).collect(),
        counts: listed.map(|l| l.counts.parts()).unwrap_or_default(),
        root: (disk.access == Access::Open && !stopped).then(|| disk.root_id.clone()),
        list: listed.map(|l| l.list),
    }
}

/// @entry for the screen. Its path is the disk's: each part of it is held to one line, the name for
/// itself, so that a long folder does not push it out.
fn shown_entry(entry: &Entry) -> abfs_ui::Entry {
    let (what, unnamed) = match (entry.what, entry.doubt()) {
        (What::Folder, _) => (texts::MAY_MISS_ENTRIES, texts::FOLDER),
        (What::File, DoubtKind::Damaged) => (texts::IS_DAMAGED, texts::FILE),
        (What::File, DoubtKind::Unverified) => (texts::IS_UNVERIFIED, texts::FILE),
        (What::File, DoubtKind::Unread) => (texts::IS_NOT_READ, texts::FILE),
    };
    let weight = match entry.doubt() {
        DoubtKind::Damaged => Weight::Damage,
        DoubtKind::Unverified | DoubtKind::Unread => Weight::Attention,
    };
    let (name, folder) = match entry.path.as_deref() {
        None => (texts::unnamed(unnamed, entry.inum.inum), None),
        Some("/") => ("/".to_string(), None),
        Some(path) => {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let folder = match folder {
                "" if path.starts_with('/') => Some(texts::in_folder("/")),
                "" => None,
                known if path.starts_with('/') => Some(texts::in_folder(&one_line(known))),
                part => Some(texts::below_unknown(&one_line(part))),
            };
            (one_line(name), folder)
        }
    };
    abfs_ui::Entry {
        name,
        folder,
        wrong: Line {
            weight,
            text: match entry.missing {
                Some(bytes) => texts::missing(what, bytes),
                None => what.to_string(),
            },
        },
    }
}
