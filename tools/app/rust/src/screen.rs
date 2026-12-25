// SPDX-License-Identifier: GPL-2.0-only
//! From a [`Snapshot`] to the screens of tools/ui: what they show, in the words of `state`. Makes no call
//! of the engine; nothing is locked while it draws.

use std::collections::BTreeSet;
use std::time::Duration;

use abfs_android_glue::one_line;
use abfs_fs_read::DoubtKind;
use abfs_ui::egui::{Context, FullOutput, RawInput};
use abfs_ui::{Action, Line, PAGE, Screens, Shown, Warning, Weight, texts};

use crate::losses::{Entry, Listed, Part, What};
use crate::rescue::{Offer, Rescue};
use crate::state::{Access, Disk, DiskState, Refusals, Snapshot};
use crate::{api, report};

impl From<abfs_ui::Form> for report::Form {
    fn from(form: abfs_ui::Form) -> report::Form {
        match form {
            abfs_ui::Form::Default => report::Form::Default,
            abfs_ui::Form::Full => report::Form::Full,
        }
    }
}

/// The least time in seconds between two copies of the same page of a list: it can change with
/// every call of another app, and a copy looks at all its entries.
const COPY_EVERY: f64 = 1.0;

/// A page of a list.
struct Page {
    list: u64,
    /// The first entry that was asked for.
    asked: usize,
    /// [`Listed::changed`] as it was then.
    changed: u64,
    /// When it was copied, on egui's clock.
    at: f64,
    part: Part,
}

/// The app's screen, from one frame to the next.
pub struct Screen {
    screens: Screens,
    /// The refused files that the user was told of, or is just now.
    told: Refusals,
    /// The roots of the disks that were open then.
    open: Vec<String>,
    versions: Vec<String>,
    /// The page of a list that is open.
    page: Option<Page>,
    /// The opens of disks whose rescue is to show all files, also when it is ended and begun again.
    all: BTreeSet<u64>,
}

impl Default for Screen {
    fn default() -> Screen {
        Screen {
            screens: Screens::default(),
            told: Refusals::default(),
            open: Vec::new(),
            versions: report::versions(),
            page: None,
            all: BTreeSet::new(),
        }
    }
}

impl Screen {
    /// The rescue of the disk whose open has the number @open, as the user wants it.
    fn rescue_of(&self, open: u64) -> Rescue {
        Rescue {
            all: self.all.contains(&open),
            ..Rescue::default()
        }
    }

    /// The warning about a file that cannot be verified, until the user answers it; @unchecked as
    /// the file's refusal has it ([`crate::error::AppError::unchecked`]).
    pub fn warn_unverified(&mut self, unchecked: bool) {
        self.screens.warn(if unchecked {
            Warning::Unchecked
        } else {
            Warning::Unverified
        });
    }

    /// The user is back in the app ([`Screens::resumed`]).
    pub fn resumed(&mut self) {
        self.screens.resumed();
    }

    /// The frame before is not on the screen, or no more ([`Screens::not_seen`]).
    pub fn not_seen(&mut self) {
        self.screens.not_seen();
    }

    /// Since when a warning is on the screen ([`Screens::warned_since`]).
    pub fn warned_since(&self) -> Option<f64> {
        self.screens.warned_since()
    }

    /// The warning, if a file was refused since the frame before; a disk opened since then comes first.
    fn tell(&mut self, snapshot: &Snapshot) {
        let open = snapshot.disks.iter().filter(|d| d.access == Access::Open);
        let open: Vec<String> = open.map(|disk| disk.root_id.clone()).collect();
        if open.iter().any(|root| !self.open.contains(root)) {
            self.screens.disk_opened();
        }
        self.open = open;
        let now = snapshot.refused;
        let told = std::mem::replace(&mut self.told, now);
        // Once the option is on there is nothing left to allow.
        if now.unverified > told.unverified && !snapshot.settings.unverified_too {
            self.warn_unverified(false);
        }
        if now.unchecked > told.unchecked {
            self.warn_unverified(true);
        }
        if now.damaged > told.damaged {
            self.screens.warn(Warning::Damaged);
        }
    }

    /// The system's Back ([`Screens::back`]).
    pub fn back(&mut self) -> bool {
        self.screens.back()
    }

    /// One frame of @snapshot with text of the size @text_scale, and what the user asked for with
    /// it; a setting is changed already then, and a report to be read is made, for the next frame.
    /// @losses copies a part of a list ([`crate::api::losses_part`]): asked for when a page of one is
    /// opened, and again when the list changed, at most once in [`COPY_EVERY`].
    pub fn frame(
        &mut self,
        ctx: &Context,
        input: RawInput,
        text_scale: f32,
        snapshot: &Snapshot,
        losses: impl FnOnce(u64, usize, usize) -> Option<Part>,
    ) -> (FullOutput, Option<Action>) {
        self.tell(snapshot);
        let disks: Vec<Disk> = snapshot
            .disks
            .iter()
            .cloned()
            .chain(snapshot.others())
            .collect();
        let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
        let (list, again_in) = self.list(&disks, snapshot.stopped.is_some(), now, losses);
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
            list,
            again_in,
            disks: disks
                .iter()
                .map(|disk| shown_disk(disk, snapshot))
                .collect(),
            unverified_too: snapshot.settings.unverified_too,
            unsaved: snapshot.unsaved,
            appearance: snapshot.settings.appearance,
            text_scale,
            versions: self.versions.clone(),
        };
        let (output, action) = self.screens.frame(ctx, input, &shown);
        match &action {
            Some(Action::StartRescue { open, root }) => {
                if api::set_rescue(*open, Some(self.rescue_of(*open))) {
                    let files = Action::OpenFiles(root.clone());
                    return (output, Some(files));
                }
                self.screens.not_rescued(*open);
            }
            // If the disk went meanwhile, so did its rescue: the next frame shows that.
            Some(Action::RescueAll { open, all }) => {
                if *all {
                    self.all.insert(*open);
                } else {
                    self.all.remove(open);
                }
                api::set_rescue(*open, Some(self.rescue_of(*open)));
            }
            Some(Action::EndRescue(open)) => {
                api::set_rescue(*open, None);
            }
            Some(Action::SetUnverifiedToo(on)) => api::set_unverified_too(*on),
            Some(Action::SetAppearance(appearance)) => api::set_appearance(*appearance),
            Some(Action::Read(form)) => {
                let text = api::report_to_share((*form).into());
                self.screens.read(*form, text.into());
            }
            Some(
                Action::OpenFiles(_)
                | Action::Share(_)
                | Action::ShareText(_)
                | Action::CloseWarning,
            )
            | None => {}
        }
        (output, action)
    }

    /// The page of the list of one of @disks that the screen wants, and in which time it is to be
    /// copied again.
    fn list(
        &mut self,
        disks: &[Disk],
        stopped: bool,
        now: f64,
        losses: impl FnOnce(u64, usize, usize) -> Option<Part>,
    ) -> (Option<abfs_ui::List>, Option<Duration>) {
        let wanted = self.screens.wanted().and_then(|(list, first)| {
            let of = |disk: &Disk| disk.listed.filter(|l| l.list == list);
            let found = disks.iter().find_map(|disk| Some((disk, of(disk)?)));
            found.map(|(disk, listed)| (disk, listed, first))
        });
        let Some((disk, listed, first)) = wanted else {
            self.page = None;
            return (None, None);
        };
        let left = self
            .page
            .as_ref()
            .and_then(|page| page.stays(&listed, first, now));
        if left.is_none() {
            let part = losses(listed.list, first, PAGE);
            self.page = part.map(|part| Page {
                list: listed.list,
                asked: first,
                changed: listed.changed,
                at: now,
                part,
            });
        }
        let list = self.page.as_ref().map(|page| abfs_ui::List {
            of: one_line(&disk.title),
            place: place(disk),
            access: one_line(&disk.access_text(stopped)),
            counts: page.part.counts.parts(),
            more: page.part.counts.more(),
            total: page.part.total,
            first: page.part.first,
            entries: page.part.entries.iter().map(shown_entry).collect(),
        });
        (list, left.filter(|left| !left.is_zero()))
    }
}

impl Page {
    /// Whether it is still to be shown for the entries of @listed from @first on: None if not, else
    /// in which time it is to be copied again, zero if it is the newest.
    fn stays(&self, listed: &Listed, first: usize, now: f64) -> Option<Duration> {
        // The part begins elsewhere if the list became shorter: the screen follows it.
        let is_it = self.list == listed.list && [self.asked, self.part.first].contains(&first);
        if !is_it {
            return None;
        }
        if self.changed == listed.changed {
            return Some(Duration::ZERO);
        }
        let left = self.at + COPY_EVERY - now;
        // More than that is a clock that went back.
        (left > 0.0 && left <= COPY_EVERY).then(|| Duration::from_secs_f64(left))
    }
}

fn weight(state: DiskState) -> Weight {
    match state {
        DiskState::NoDamageRecorded => Weight::Plain,
        DiskState::CheckDue | DiskState::Unread => Weight::Attention,
        DiskState::DamageRecorded | DiskState::DamageFound => Weight::Damage,
    }
}

fn place(disk: &Disk) -> String {
    one_line(&texts::place(&disk.root_id, &disk.device))
}

/// @disk, one of @snapshot, for the screen.
fn shown_disk(disk: &Disk, snapshot: &Snapshot) -> abfs_ui::Disk {
    let stopped = snapshot.stopped.is_some();
    // Once the engine stopped nothing can be read; an earlier state of a disk has the id of the open one.
    let is_read = disk.access == Access::Open && !stopped;
    let mut offers = snapshot.rescues.iter();
    let offer = offers.find(|offer| is_read && offer.root_id == disk.root_id);
    let state = disk.state_text().map(|text| Line {
        weight: weight(disk.known()),
        text,
    });
    let note = disk.note().map(|text| Line {
        weight: Weight::Attention,
        text: text.into(),
    });
    let listed = disk.listed.filter(|l| l.counts.any());
    abfs_ui::Disk {
        key: (disk.root_id.clone(), disk.listed.map(|l| l.list)),
        name: one_line(&disk.title),
        place: place(disk),
        access: one_line(&disk.access_text(stopped)),
        lines: state.into_iter().chain(note).collect(),
        counts: listed.map(|l| l.counts.parts()).unwrap_or_default(),
        root: is_read.then(|| disk.root_id.clone()),
        list: listed.map(|l| l.list),
        rescue: offer.map(shown_rescue),
    }
}

fn shown_rescue(offer: &Offer) -> abfs_ui::Rescue {
    let choice = offer.on.unwrap_or_default().choice;
    abfs_ui::Rescue {
        open: offer.open,
        root: choice.root_id(&offer.root_id),
        on: offer.on.map(|on| on.all),
    }
}

/// @entry for the screen. Its path is the disk's: each part of it is held to one line, the name for
/// itself, so that a long folder does not push it out.
fn shown_entry(entry: &Entry) -> abfs_ui::Entry {
    let (what, unnamed) = match (entry.what, entry.doubt()) {
        (What::Folder, _) => (texts::MAY_MISS_ENTRIES, texts::FOLDER),
        (What::File, DoubtKind::Damaged) => (texts::IS_DAMAGED, texts::FILE),
        // With a number the parts are more than possible.
        (What::File, DoubtKind::Unverified) if entry.unchecked && entry.missing.is_none() => {
            (texts::IS_UNCHECKED, texts::FILE)
        }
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
                Some(missing) => texts::missing(what, missing.bytes, missing.more),
                None => what.to_string(),
            },
        },
    }
}
