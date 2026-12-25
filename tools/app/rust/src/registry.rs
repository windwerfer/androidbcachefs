// SPDX-License-Identifier: GPL-2.0-only
//! The open volumes and what the provider asks of them (plan-goal5 4.1). Lives on the engine
//! thread only (`api`): every method runs the engine.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::sync::{Arc, Mutex};

use abfs_android_glue::{Priority, breaks_a_line, log};
use abfs_fs_read::{
    Cause, Damage, Doubt, DoubtKind, Kind as Ino, NamedSource, Origin, Stat, State, SubvolInum,
    Super, Volume,
};
use abfs_ui::texts::{self, LOCKED};
use bcachefs_kernel::os::block_source::{BlockSource, SourceError};

use crate::error::{AppError, Kind, Result, source_kind};
use crate::foreign;
use crate::id::{DocId, ROOT, uuid_text};
use crate::losses::{Entry as Loss, Key, Lists, What, locked as lists_of};
use crate::mime;
use crate::resolve::{self, Tree};
use crate::rows::{DocRow, RootRow, millis};
use crate::state::{Access, Disk, DiskState};

/// Why a disk is gone, for beside the word that it is: without the source's own word for it.
fn gone_reason(why: &AppError) -> String {
    let device = format!(" ({})", SourceError::Gone);
    let why = why.unnamed();
    why.strip_suffix(device.as_str()).unwrap_or(why).to_string()
}

/// The bytes a failed call reads again from its source, to learn whether the device is gone.
const PROBE_BYTES: usize = 512;

/// Every entry a document was listed as, each once: a directory has one, a regular file with hard
/// links may have several.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Known {
    entries: Vec<Entry>,
    /// The one listed last.
    last: usize,
}

/// A name in a directory.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    dir: SubvolInum,
    name: Vec<u8>,
}

impl Known {
    fn latest(&self) -> &Entry {
        &self.entries[self.last]
    }
}

/// @inum remembered as listed under @name in the directory @dir.
fn remember(
    known: &mut HashMap<SubvolInum, Known>,
    inum: SubvolInum,
    name: Vec<u8>,
    dir: SubvolInum,
) {
    let k = known.entry(inum).or_default();
    let entry = Entry { dir, name };
    k.last = k
        .entries
        .iter()
        .position(|e| *e == entry)
        .unwrap_or_else(|| {
            k.entries.push(entry);
            k.entries.len() - 1
        });
}

/// How a document is reached.
#[derive(Debug, Default)]
struct Way<'a> {
    entries: Vec<&'a Entry>,
    /// The document itself and what it is reached through: directories, and symlinks.
    at: HashSet<SubvolInum>,
}

/// The entries that lead from the root to @from, as far as listed (@known): every entry of it, and
/// of the directories above it, once; and where @also says that a document on the way depends on
/// others, theirs too.
fn way(
    known: &HashMap<SubvolInum, Known>,
    from: SubvolInum,
    also: impl Fn(SubvolInum) -> Vec<SubvolInum>,
) -> Way<'_> {
    let mut way = Way::default();
    let mut todo = vec![from];
    while let Some(at) = todo.pop() {
        if !way.at.insert(at) {
            continue;
        }
        todo.extend(also(at));
        for entry in known.get(&at).map_or(&[][..], |k| &k.entries) {
            way.entries.push(entry);
            todo.push(entry.dir);
        }
    }
    way
}

/// Whether @inum is @ancestor or below it, by the directories each inode was listed in (@known):
/// no disk read, so a document not listed since the open is not below anything. Each directory
/// is visited once, so a loop in @known (never made by a sound filesystem) ends.
fn below(known: &HashMap<SubvolInum, Known>, ancestor: SubvolInum, inum: SubvolInum) -> bool {
    way(known, inum, |_| Vec::new()).at.contains(&ancestor)
}

/// The most bytes of names in a [`path`]: Linux's `PATH_MAX`.
const PATH_BYTES: usize = 4096;

/// Where @inum is, by the names each was listed under last (@known): from the root on, beginning with
/// `/`, or as far up as is known, without. None if it was not listed.
fn path(known: &HashMap<SubvolInum, Known>, inum: SubvolInum) -> Option<String> {
    let (mut names, mut bytes) = (Vec::new(), 0);
    let mut passed = HashSet::new();
    let mut at = inum;
    while at != ROOT
        && passed.insert(at)
        && let Some(entry) = known.get(&at).map(Known::latest)
    {
        bytes += entry.name.len() + 1;
        if bytes > PATH_BYTES {
            break;
        }
        names.push(String::from_utf8_lossy(&entry.name));
        at = entry.dir;
    }
    names.reverse();
    let path = names.join("/");
    if at == ROOT {
        Some(format!("/{path}"))
    } else {
        (!path.is_empty()).then_some(path)
    }
}

/// Whether the failure @kind of an open or a listing puts what was asked for in the list. Not that the
/// disk is gone: that is said of the disk, and would list all that is asked for after an unplug.
/// Nor what says that there is no such document or no key; that something is not there to which the disk
/// itself refers has another kind ([`missing`]).
fn is_loss(kind: Kind) -> bool {
    !matches!(
        kind,
        Kind::Gone | Kind::NotFound | Kind::NotADirectory | Kind::KeyNeeded
    )
}

/// Whether the option "Open unverified files too" gives out the file that @doubt is of: all of the way to it
/// must have been checked, which the kind alone does not say.
fn admits(doubt: &Doubt) -> bool {
    doubt.kind == DoubtKind::Unverified && !doubt.unchecked
}

/// Whether the handle @h still reads its file, now that @doubt speaks against it: only if the option was on at
/// its open, whatever it is now.
fn still_reads_on(h: &Handle, doubt: &Doubt) -> bool {
    h.unverified_too && admits(doubt)
}

/// What a read of a file puts it in the list for: its failure, or what speaks against it if the bytes are given
/// out all the same.
fn to_list(read: &Result<(Vec<u8>, Option<AppError>)>) -> Option<&AppError> {
    match read {
        Ok((_, doubted)) => doubted.as_ref(),
        Err(e) => Some(e),
    }
}

/// A regular file that an open gives out.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Given {
    file: SubvolInum,
    size: u64,
    /// What speaks against it, if it is given out all the same ([`admits`]).
    doubted: Option<AppError>,
}

/// @file (its inode and size) as an open gives it out, @doubted being what speaks against it: that is why
/// it is refused, also if there is no such file, unless the option @admits it and is @on.
fn given(
    file: Result<(SubvolInum, u64)>,
    doubted: Option<AppError>,
    admits: bool,
    on: bool,
) -> Result<Given> {
    match (file, doubted) {
        (Ok((file, size)), None) => Ok(Given {
            file,
            size,
            doubted: None,
        }),
        (Ok((file, size)), Some(e)) if admits && on => Ok(Given {
            file,
            size,
            doubted: Some(e),
        }),
        (Ok(_), Some(e)) => Err(e.with_liftable(admits)),
        (Err(_), Some(e)) | (Err(e), None) => Err(e),
    }
}

/// What a symlink resolved to (`resolve`).
#[derive(Debug, Clone, Default)]
struct Link {
    /// None if it is left out.
    target: Option<(SubvolInum, Ino)>,
    /// What was looked up by name on the way, the target among it.
    passed: Vec<(SubvolInum, Ino)>,
    /// The directory that did not have the name looked up last.
    missed: Option<SubvolInum>,
}

/// What the last listing of a folder left out that should perhaps be there.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LeftOut {
    /// None: nobody knows, as a part of the folder could not be read, or it is not known whether what was left
    /// out would be shown ([`counts`]).
    entries: Option<u64>,
    /// Why, the worst of all.
    doubt: Doubt,
}

/// What is said of a disk in other apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Said {
    /// Above the entries of each folder: what is known of the index.
    folders: State,
    /// Beside the disk's name: of all of it.
    root: State,
}

impl Said {
    /// Of @disk, with @folders known of its index. Beside its name also the damage that was known when it was
    /// closed before, as on the screen ([`Disk::known`]).
    fn of(disk: &Disk, folders: State) -> Said {
        Said {
            folders,
            root: folders.max(disk.known().met()),
        }
    }

    fn is_worse_than(self, before: Said) -> bool {
        self.folders > before.folders || self.root > before.root
    }
}

/// One open filesystem.
struct Open {
    /// This open's number in the process, never reused: the handles of its documents name it.
    serial: u64,
    /// Its list of losses ([`Lists`]).
    list: u64,
    uuid: [u8; 16],
    title: String,
    device: String,
    /// What the disk said before the open.
    said: Super,
    /// The device, asked directly whether it is gone after a failure that does not say so.
    source: Arc<dyn BlockSource>,
    /// None: encrypted, shown locked, never opened.
    vol: Option<Volume>,
    /// The origins of damage logged, each once.
    logged: BTreeSet<Origin>,
    /// Why it is gone (the device was unplugged), of [`Kind::Gone`]; its documents are no longer found.
    gone: Option<AppError>,
    /// Every entry listed since the open, by inode: a document's name and its directory.
    known: HashMap<SubvolInum, Known>,
    links: HashMap<SubvolInum, Link>,
    /// The symlinks that resolved to each directory: they are listed with its id, so each is a way
    /// to it.
    leading: HashMap<SubvolInum, Vec<SubvolInum>>,
    /// The directories whose last listing left entries out. It says nothing against the entries listed.
    incomplete: HashMap<SubvolInum, LeftOut>,
    /// As of the last call; None before the end of the open.
    told: Option<Said>,
}

/// An open volume's tree as [`resolve`] reads it; entries it lists are remembered as known, and
/// kept in @passed, and where one was not found in @missed.
struct VolTree<'a> {
    vol: &'a mut Volume,
    known: &'a mut HashMap<SubvolInum, Known>,
    passed: Vec<(SubvolInum, Ino)>,
    missed: Option<SubvolInum>,
}

impl Tree for VolTree<'_> {
    fn root(&self) -> SubvolInum {
        self.vol.root()
    }

    fn parent(&mut self, dir: SubvolInum) -> Result<SubvolInum> {
        if let Some(known) = self.known.get(&dir) {
            return Ok(known.latest().dir);
        }
        let found = self.vol.parent(dir);
        let (parent, name) = found.map_err(|e| missing(self.vol, AppError::fs(&e, Kind::Io)))?;
        remember(self.known, dir, name.into_encoded_bytes(), parent);
        Ok(parent)
    }

    fn lookup(&mut self, dir: SubvolInum, name: &[u8]) -> Result<Option<(SubvolInum, Ino)>> {
        let Some(inum) = self
            .vol
            .lookup(dir, OsStr::from_bytes(name))
            .map_err(|e| missing(self.vol, AppError::fs(&e, Kind::Io)))?
        else {
            self.missed = Some(dir);
            return Ok(None);
        };
        remember(self.known, inum, name.to_vec(), dir);
        let found = (inum, stat(self.vol, self.known, inum)?.kind);
        self.passed.push(found);
        Ok(Some(found))
    }

    fn read_link(&mut self, link: SubvolInum) -> Result<Vec<u8>> {
        self.vol
            .read_link(link)
            .map(std::ffi::OsString::into_encoded_bytes)
            .map_err(|e| AppError::fs(&e, Kind::Io))
    }
}

/// The error of a call on the handle @handle that is not open.
fn not_open(handle: u64) -> AppError {
    AppError::new(
        Kind::NotFound,
        format!("handle {handle}: not open (released, or never opened)"),
    )
}

/// The error of a call that needs the locked volume @title open.
fn locked(title: &str) -> AppError {
    AppError::new(Kind::KeyNeeded, format!("{title}: {LOCKED}"))
}

/// A filesystem's name for the user: its label, or its UUID if it has none. The disk's writer chose the
/// label, and the screen has it on a line of its own text: what [`breaks_a_line`] is shown as U+FFFD.
fn title(said: &Super) -> String {
    match said.label.as_slice() {
        [] => uuid_text(&said.uuid),
        label => String::from_utf8_lossy(label).replace(
            breaks_a_line,
            char::REPLACEMENT_CHARACTER.encode_utf8(&mut [0; 4]),
        ),
    }
}

/// The disk that @said this of itself, on @device, @damage being known of it.
fn disk(said: &Super, device: &str, access: Access, damage: &Damage) -> Disk {
    Disk {
        root_id: uuid_text(&said.uuid),
        title: title(said),
        device: device.to_string(),
        access,
        state: DiskState::of(damage, said.check_due),
        not_removed_safely: said.not_shut_down,
        listed: None,
    }
}

/// Whether the disk itself says that there is an inode @inum, as far as that was read (@known): it is the
/// root, or an entry names it. Of any other id nothing says whether it was made up, is of a file deleted
/// before, or of one that is lost.
fn refers_to(known: &HashMap<SubvolInum, Known>, inum: SubvolInum) -> bool {
    inum == ROOT || known.contains_key(&inum)
}

/// The failure @e on something the disk refers to: that it is not there is damage, or once a read failed
/// perhaps only that.
fn missing(vol: &Volume, e: AppError) -> AppError {
    if e.kind != Kind::NotFound {
        return e;
    }
    let doubt = vol.doubt_of_failure(e.unnamed());
    e.told_as(doubt.kind.into())
}

/// @e, the failure of an entry; Err if it is not the entry's own.
fn own(e: AppError) -> Result<AppError> {
    match e.kind {
        Kind::Gone | Kind::Timeout | Kind::Refused | Kind::KeyNeeded | Kind::Internal => Err(e),
        _ => Ok(e),
    }
}

/// What the failure @e, an entry's [`own`], says of it.
fn doubt_of(vol: &Volume, e: &AppError) -> Doubt {
    match e.kind {
        // Known, whatever else could not be read.
        Kind::Damaged => Doubt::new(DoubtKind::Damaged, e.unnamed()),
        _ => vol.doubt_of_failure(e.unnamed()),
    }
}

/// Whether an entry left out for @doubt, whose row @failed or not, is one that would be shown. What gets no
/// row without a failure may be a device node or a symlink that leads nowhere: those are left out of a sound
/// folder too, and a doubt that touches many files touches them as well.
fn counts(doubt: DoubtKind, failed: bool) -> bool {
    match doubt {
        DoubtKind::Damaged => true,
        DoubtKind::Unread => failed,
        DoubtKind::Unverified => false,
    }
}

/// The inode @inum. `NotFound` only if nothing refers to it ([`refers_to`]).
fn stat(vol: &Volume, known: &HashMap<SubvolInum, Known>, inum: SubvolInum) -> Result<Stat> {
    vol.stat(inum).map_err(|e| {
        let e = AppError::fs(&e, Kind::Io);
        if refers_to(known, inum) {
            missing(vol, e)
        } else {
            e
        }
    })
}

impl Open {
    /// What is known of its damage: of a locked one what its superblock says.
    fn damage(&self) -> Damage {
        let vol = self.vol.as_ref();
        vol.map_or_else(|| self.said.damage.clone(), Volume::damage)
    }

    /// What @damage, its own, says of its index, on which its folders depend ([`Volume::index`]).
    fn index(&self, damage: &Damage) -> State {
        let vol = self.vol.as_ref();
        vol.map_or_else(|| damage.index(), |vol| vol.index(damage))
    }

    /// What is told above the entries of the folder @dir, after its listing. A locked disk shows none,
    /// damaged or not, so nothing is said of them.
    fn warning(&self, dir: SubvolInum) -> Option<String> {
        self.vol.as_ref()?;
        let left_out = self.incomplete.get(&dir).map(|left| {
            let damage = left.doubt.kind != DoubtKind::Unread;
            texts::left_out(left.entries, damage)
        });
        let disk = match self.index(&self.damage()) {
            State::NothingMet => None,
            State::Unread => Some(texts::DISK_UNREAD.to_string()),
            State::Damaged => Some(texts::DISK_DAMAGED.to_string()),
        };
        let parts: Vec<String> = left_out.into_iter().chain(disk).collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// As it is now, without its list; and what is known of its index.
    fn disk(&self) -> (Disk, State) {
        let access = match (&self.gone, &self.vol) {
            (Some(why), _) => Access::Gone(gone_reason(why)),
            (None, Some(_)) => Access::Open,
            (None, None) => Access::Locked,
        };
        let damage = self.damage();
        let disk = disk(&self.said, &self.device, access, &damage);
        (disk, self.index(&damage))
    }

    fn log_damage(&mut self) {
        self.log_new(&self.damage());
    }

    /// @damage logged when it first shows, once for each origin.
    fn log_new(&mut self, damage: &Damage) {
        for origin in [
            Origin::Recorded,
            Origin::Found,
            Origin::Unread,
            Origin::Passing,
        ] {
            if damage.has(origin) && self.logged.insert(origin) {
                log(
                    Priority::Warn,
                    &format!("{}: {}", self.title, damage.line(origin)),
                );
            }
        }
    }

    fn doc_id(&self, inum: SubvolInum) -> String {
        DocId {
            uuid: self.uuid,
            inum,
        }
        .to_string()
    }

    /// `NotFound` if the subvolume of @inum is not there and nothing refers to @inum: a made-up id, or one
    /// kept from before the subvolume was deleted. That is no damage, so the engine is not to look it up.
    fn may_have_subvolume(&self, inum: SubvolInum) -> Result<()> {
        let unknown = inum.subvol != ROOT.subvol && !refers_to(&self.known, inum);
        let vol = self.vol.as_ref().filter(|_| unknown);
        if vol.is_some_and(|vol| vol.lacks_subvolume(inum.subvol)) {
            let id = self.doc_id(inum);
            return Err(AppError::new(
                Kind::NotFound,
                format!("{id}: no such subvolume"),
            ));
        }
        Ok(())
    }

    fn vol(&mut self) -> Result<&mut Volume> {
        self.vol.as_mut().ok_or_else(|| locked(&self.title))
    }

    /// The inode @inum names on the way to its data: itself, or a symlink's target.
    fn shown(&mut self, inum: SubvolInum) -> Result<Option<(SubvolInum, Stat)>> {
        let Some(vol) = self.vol.as_mut() else {
            return Err(locked(&self.title));
        };
        let st = stat(vol, &self.known, inum)?;
        match st.kind {
            Ino::Dir | Ino::File => Ok(Some((inum, st))),
            Ino::Other => Ok(None),
            Ino::Symlink => {
                let target = match self.links.get(&inum) {
                    Some(link) => link.target,
                    None => {
                        let Some(dir) = self.known.get(&inum).map(|k| k.latest().dir) else {
                            return Ok(None);
                        };
                        let mut tree = VolTree {
                            vol: &mut *vol,
                            known: &mut self.known,
                            passed: Vec::new(),
                            missed: None,
                        };
                        let target = resolve::resolve(&mut tree, dir, inum)?;
                        let (passed, missed) = (tree.passed, tree.missed);
                        let link = Link {
                            target,
                            passed,
                            missed,
                        };
                        self.links.insert(inum, link);
                        if let Some((dir, Ino::Dir)) = target {
                            self.leading.entry(dir).or_default().push(inum);
                        }
                        target
                    }
                };
                match target {
                    Some((t, _)) => Ok(Some((t, stat(vol, &self.known, t)?))),
                    None => Ok(None),
                }
            }
        }
    }

    /// @inum's row under @name, or None if it is left out (documents-provider.md, *Documents*). A
    /// symlink to a directory carries the directory's id, so its children list (owner, Q2 = a); a
    /// symlink to a regular file keeps its own id.
    fn row(&mut self, inum: SubvolInum, name: &[u8]) -> Result<Option<DocRow>> {
        let Some((target, st)) = self.shown(inum)? else {
            return Ok(None);
        };
        let name = String::from_utf8_lossy(name).into_owned();
        let dir = st.kind == Ino::Dir;
        Ok(Some(DocRow {
            document_id: self.doc_id(if dir { target } else { inum }),
            mime: if dir { mime::DIR } else { mime::of_name(&name) },
            name,
            size: (!dir).then_some(st.size),
            mtime_ms: Some(millis(st.mtime.sec, st.mtime.nsec)),
        }))
    }

    fn root_row(&mut self) -> Result<DocRow> {
        let mtime_ms = match &self.vol {
            Some(vol) => {
                let st = stat(vol, &self.known, ROOT)?;
                Some(millis(st.mtime.sec, st.mtime.nsec))
            }
            None => None,
        };
        Ok(DocRow {
            document_id: self.doc_id(ROOT),
            name: self.title.clone(),
            mime: mime::DIR,
            size: None,
            mtime_ms,
        })
    }

    fn document(&mut self, inum: SubvolInum) -> Result<DocRow> {
        if inum == ROOT {
            return self.root_row();
        }
        self.vol()?;
        let known = self.known.get(&inum).cloned().ok_or_else(|| {
            AppError::new(
                Kind::NotFound,
                format!(
                    "{}: not listed since the volume was opened",
                    self.doc_id(inum)
                ),
            )
        })?;
        self.row(inum, &known.latest().name)?.ok_or_else(|| {
            AppError::new(
                Kind::NotFound,
                format!("{}: not shown (documents-provider.md)", self.doc_id(inum)),
            )
        })
    }

    /// The rows of the directory @dir. An entry that cannot be read or whose row fails, or that is left out
    /// though it cannot be trusted, does not fail the others, nor does a part of the directory: @dir is
    /// noted as incomplete. A device that no longer reads does.
    fn children(&mut self, dir: SubvolInum) -> Result<Vec<DocRow>> {
        if self.vol.is_none() && dir == ROOT {
            return Ok(Vec::new());
        }
        let begin = self.failed_reads().0;
        let Some(vol) = &self.vol else {
            return Err(locked(&self.title));
        };
        if stat(vol, &self.known, dir)?.kind != Ino::Dir {
            return Err(AppError::new(
                Kind::NotADirectory,
                format!("{}: not a directory", self.doc_id(dir)),
            ));
        }
        // The directory is there: what is not is something it names.
        let failed = |e: &abfs_fs_read::Error| missing(vol, AppError::fs(e, Kind::Io));
        let listing = vol.list_dir(dir).map_err(|e| failed(&e))?;
        let mut worst = None;
        for e in listing.gaps.iter().chain(&listing.lost) {
            worst = Doubt::worst(worst, Some(doubt_of(vol, &own(failed(e))?)));
        }
        let mut lost = listing.lost.len() as u64;
        let mut all_count = listing.gaps.is_empty();
        let mut rows = Vec::with_capacity(listing.entries.len());
        for e in listing.entries {
            let name = e.name.into_encoded_bytes();
            remember(&mut self.known, e.inum, name.clone(), dir);
            let failed = match self.row(e.inum, &name) {
                Ok(Some(row)) => {
                    rows.push(row);
                    continue;
                }
                Ok(None) => None,
                Err(e) => Some(e),
            };
            let row_failed = failed.is_some();
            if let Some(doubt) = self.doubt_left_out(e.inum, failed)? {
                lost += 1;
                all_count &= counts(doubt.kind, row_failed);
                worst = Doubt::worst(worst, Some(doubt));
            }
        }
        if worst.is_some()
            && let Err(e) = self.still_reads(begin)
        {
            return Err(AppError::new(
                source_kind(&e),
                format!("{}: {e}", self.device),
            ));
        }
        let entries = all_count.then_some(lost);
        let left_out = worst.map(|doubt| LeftOut { entries, doubt });
        self.note_incomplete(dir, left_out);
        Ok(rows)
    }

    /// Why the entry @inum, which gets no row, should perhaps have one: None if it is rightly left
    /// out. @failed is the error its row failed with. Err: a failure that is not the entry's own.
    fn doubt_left_out(
        &mut self,
        inum: SubvolInum,
        failed: Option<AppError>,
    ) -> Result<Option<Doubt>> {
        let failed = failed.map(own).transpose()?;
        let failed = match self.doubt(inum) {
            Ok(Some(doubt)) => return Ok(Some(doubt)),
            Ok(None) => failed,
            Err(e) => Some(own(e)?),
        };
        let vol = self.vol()?;
        Ok(failed.map(|e| doubt_of(vol, &e)))
    }

    /// What the listing of @dir just made has @left_out, in place of the last one's; logged if it is new.
    fn note_incomplete(&mut self, dir: SubvolInum, left_out: Option<LeftOut>) {
        let Some(mut left_out) = left_out else {
            self.incomplete.remove(&dir);
            return;
        };
        let what = match left_out.entries {
            Some(n) => format!("{n} of its entries left out"),
            None => "entries left out, how many is not known".to_string(),
        };
        left_out.doubt.why = format!("{what}: {}", left_out.doubt.why);
        if self.incomplete.get(&dir) != Some(&left_out) {
            let (title, id, doubt) = (&self.title, self.doc_id(dir), &left_out.doubt);
            log(
                Priority::Warn,
                &format!("{title}: {id}: {:?}: {}", doubt.kind, doubt.why),
            );
            self.incomplete.insert(dir, left_out);
        }
    }

    /// Whether the device still reads: [`PROBE_BYTES`] at 0.
    fn probe(&self) -> std::result::Result<(), SourceError> {
        self.source.read_at(0, &mut [0; PROBE_BYTES])
    }

    /// [`Volume::failed_reads`]; none of a locked volume.
    fn failed_reads(&self) -> (u64, Option<SourceError>) {
        let vol = self.vol.as_ref();
        vol.map_or((0, None), Volume::failed_reads)
    }

    /// As [`Self::probe`], but not after a timeout, if the last read that failed since there were
    /// @begin such is one: a device that did not answer would answer the probe only after more
    /// timeouts and a reset.
    fn still_reads(&self, begin: u64) -> std::result::Result<(), SourceError> {
        match self.failed_reads() {
            (failed, Some(SourceError::Timeout)) if failed != begin => Err(SourceError::Timeout),
            _ => self.probe(),
        }
    }

    /// What the document @at depends on besides its entries: as a symlink, all it was resolved
    /// through; as a directory, the symlinks that carry its id.
    fn depends_on(&self, at: SubvolInum) -> Vec<SubvolInum> {
        let link = self.links.get(&at).into_iter();
        let through = link.flat_map(|l| l.passed.iter().chain(&l.target).map(|(at, _)| *at));
        let leading = self.leading.get(&at).into_iter().flatten().copied();
        through.chain(leading).collect()
    }

    /// What speaks against the document @inum: against its inode and data, or a directory's names;
    /// against every entry it was listed as, and those of the directories above; for a symlink also
    /// against its target and the way there; for a directory, @inum or one above, against each
    /// symlink that was listed as it; and what the last listing of the directory @inum left out. An
    /// id not listed since the open has no way: nothing was said of its name.
    fn doubt(&mut self, inum: SubvolInum) -> Result<Option<Doubt>> {
        let shown = self.shown(inum);
        let vol = self.vol.as_ref().ok_or_else(|| locked(&self.title))?;
        let way = way(&self.known, inum, |at| self.depends_on(at));
        let mut read = HashSet::from([inum]);
        read.extend(self.links.get(&inum).and_then(|l| l.target).map(|t| t.0));
        for (at, link) in way.at.iter().filter_map(|at| self.links.get_key_value(at)) {
            let links = link.passed.iter().filter(|(_, kind)| *kind == Ino::Symlink);
            read.extend(links.map(|(link, _)| *link));
            read.insert(*at);
            read.extend(link.missed);
        }
        let mut worst = self.incomplete.get(&inum).map(|left| left.doubt.clone());
        for at in read {
            let doubt = match vol.doubt(at).map_err(|e| AppError::fs(&e, Kind::Io)) {
                Err(e) if e.kind == Kind::NotFound && refers_to(&self.known, at) => {
                    Some(vol.doubt_of_failure(e.unnamed()))
                }
                doubt => doubt?,
            };
            worst = Doubt::worst(worst, doubt);
        }
        for Entry { dir, name } in way.entries {
            let doubt = vol
                .doubt_of_entry(*dir, OsStr::from_bytes(name))
                .map_err(|e| AppError::fs(&e, Kind::Io))?;
            worst = Doubt::worst(worst, doubt);
        }
        if worst.is_none() {
            shown?;
        }
        Ok(worst)
    }

    /// As [`Self::file`], @shown being its [`Self::shown`], refused if it cannot be trusted, or with
    /// @unverified_too if not even that option [`admits`] it; that comes first, as damage may be why it is
    /// not a file.
    fn trusted_file(
        &mut self,
        inum: SubvolInum,
        shown: Result<Option<(SubvolInum, Stat)>>,
        unverified_too: bool,
    ) -> Result<Given> {
        let file = shown.and_then(|shown| self.regular(inum, shown));
        let doubt = self.doubt(inum)?;
        let admitted = doubt.as_ref().is_some_and(admits);
        let doubted = doubt.map(|d| AppError::doubted(&self.doc_id(inum), &d));
        given(file, doubted, admitted, unverified_too)
    }

    /// The regular file @inum names (itself or a symlink's target) and its size.
    fn file(&mut self, inum: SubvolInum) -> Result<(SubvolInum, u64)> {
        let shown = self.shown(inum)?;
        self.regular(inum, shown)
    }

    /// As [`Self::file`], @shown being what @inum names.
    fn regular(
        &self,
        inum: SubvolInum,
        shown: Option<(SubvolInum, Stat)>,
    ) -> Result<(SubvolInum, u64)> {
        match shown {
            Some((file, st)) if st.kind == Ino::File => Ok((file, st.size)),
            _ => Err(AppError::new(
                Kind::NotFound,
                format!("{}: not a regular file", self.doc_id(inum)),
            )),
        }
    }

    /// Whether the document @inum, @shown being its [`Self::shown`], is a file, or may be one: what it is
    /// was not read, or it is a symlink that was not listed, so nobody knows where it leads.
    fn may_be_file(&self, inum: SubvolInum, shown: &Result<Option<(SubvolInum, Stat)>>) -> bool {
        match (shown, &self.vol) {
            (Ok(Some((_, st))), _) => st.kind == Ino::File,
            (Ok(None), Some(vol)) => {
                let is = |st: Stat| st.kind == Ino::Symlink;
                !self.known.contains_key(&inum) && stat(vol, &self.known, inum).is_ok_and(is)
            }
            (Ok(None), None) => false,
            // Nothing refers to it.
            (Err(e), _) => e.kind != Kind::NotFound,
        }
    }

    /// The file to list when the document @inum was refused as @kind: a symlink's target, so that it is
    /// listed once whichever way it is asked for, unless only the symlink is why.
    fn refused_file(&mut self, inum: SubvolInum, kind: Kind) -> SubvolInum {
        let target = self.links.get(&inum).and_then(|link| link.target);
        let Some((file, Ino::File)) = target else {
            return inum;
        };
        let least = match kind {
            Kind::Damaged => DoubtKind::Damaged,
            Kind::Unverified => DoubtKind::Unverified,
            _ => return file,
        };
        match self.doubt(file) {
            Ok(Some(doubt)) if doubt.kind >= least => file,
            // Not known to be the file's own.
            Ok(_) | Err(_) => inum,
        }
    }

    /// The folder @dir for the list, after its listing: @failed is its error, if it failed.
    fn lost_folder(&self, dir: SubvolInum, failed: Option<&AppError>) -> Option<Loss> {
        let why = match failed {
            Some(e) => is_loss(e.kind).then(|| e.clone()),
            None => {
                let missed = self.incomplete.get(&dir);
                missed.map(|left| AppError::of_doubt(&left.doubt, left.doubt.why.as_str()))
            }
        };
        why.map(|e| Loss::new(What::Folder, dir, path(&self.known, dir), &e))
    }
}

/// An open document (`Provider.open`): the regular file @inum of the volume open @serial. It
/// reads only while that open lasts: after the volume closes it fails for good, also when the
/// same filesystem opens again (jni-boundary.md, *Ownership*).
#[derive(Debug, Clone)]
struct Handle {
    serial: u64,
    inum: SubvolInum,
    /// What a read that fails is listed as, also after the volume closed: its list, the file whose
    /// bytes are read, and its path.
    list: u64,
    file: SubvolInum,
    path: Option<String>,
    /// [`Volume::errors`] just before the file was last judged.
    judged: u64,
    /// The option "Open unverified files too" as it was at the open: it stays that of the handle.
    unverified_too: bool,
}

/// A document opened: its handle for `read` and `release`, and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opened {
    pub handle: u64,
    pub size: u64,
}

/// Why a filesystem was not opened, and the disk if its superblock could be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub error: AppError,
    pub disk: Option<Box<Disk>>,
}

impl From<AppError> for Refused {
    fn from(error: AppError) -> Refused {
        Refused { error, disk: None }
    }
}

/// Every open volume, and every open document's handle.
#[derive(Default)]
pub struct Registry {
    volumes: Vec<Open>,
    /// The last serial given to a volume open; 0 before the first.
    opens: u64,
    handles: HashMap<u64, Handle>,
    /// The last handle given; 0 before the first, so 0 is never a handle.
    last_handle: u64,
    /// Shared with who reads them without waiting for a call here.
    lists: Arc<Mutex<Lists>>,
}

impl Registry {
    pub(crate) fn new(lists: Arc<Mutex<Lists>>) -> Registry {
        Registry {
            lists,
            ..Registry::default()
        }
    }

    /// The filesystem on @dev, named @device in its root's summary, opened read-only and
    /// registered; its root id. An encrypted one is registered locked, without an open.
    pub fn open(&mut self, dev: NamedSource, device: &str) -> std::result::Result<String, Refused> {
        let sb = abfs_fs_read::read_super(&dev)
            .map_err(|e| foreign::refusal(dev.source.as_ref(), device, &e))?;
        let root_id = uuid_text(&sb.uuid);
        if self.volumes.iter().any(|v| v.uuid == sb.uuid) {
            return Err(AppError::new(
                Kind::Unsupported,
                format!("{root_id}: a filesystem of this UUID is open already"),
            )
            .into());
        }
        let lists = &self.lists;
        let refused = |e: &abfs_fs_read::Error, otherwise| {
            let error = AppError::fs(e, otherwise);
            let mut disk = disk(
                &sb,
                device,
                Access::CannotOpen(error.unnamed().to_string()),
                &sb.damage,
            );
            if error.cause == Cause::Damaged {
                disk.state = DiskState::DamageFound;
            } else if e.device_error().is_some() {
                disk.state = disk.state.max(DiskState::Unread);
            }
            disk.listed = lists_of(lists).refused(Key::of(&sb));
            Refused {
                error,
                disk: Some(Box::new(disk)),
            }
        };
        let vol = if sb.needs_passphrase {
            None
        } else {
            let fs = abfs_fs_read::open_engine(std::slice::from_ref(&dev), None)
                .map_err(|e| refused(&e, Kind::Io))?;
            Some(Volume::new(fs).map_err(|e| refused(&e, Kind::Internal))?)
        };
        self.opens += 1;
        let mut open = Open {
            serial: self.opens,
            list: lists_of(&self.lists).begin(Key::of(&sb)),
            uuid: sb.uuid,
            title: title(&sb),
            device: device.to_string(),
            said: sb,
            source: Arc::clone(&dev.source),
            vol,
            logged: BTreeSet::new(),
            gone: None,
            known: HashMap::new(),
            links: HashMap::new(),
            leading: HashMap::new(),
            incomplete: HashMap::new(),
            told: None,
        };
        open.log_damage();
        self.volumes.push(open);
        Ok(root_id)
    }

    fn index(&self, uuid: &[u8; 16]) -> Result<usize> {
        self.volumes
            .iter()
            .position(|v| v.uuid == *uuid)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{}: not open", uuid_text(uuid))))
    }

    /// What is known of the damage of the volume @root_id ([`Volume::damage`]).
    pub fn damage(&self, root_id: &str) -> Result<Damage> {
        Ok(self.volumes[self.root_index(root_id)?].damage())
    }

    fn root_index(&self, root_id: &str) -> Result<usize> {
        let uuid = crate::id::parse_uuid(root_id)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{root_id:?}: no root id")))?;
        self.index(&uuid)
    }

    /// The volume @root_id closed and removed, the last known of its damage and its list kept. A failure
    /// of the engine's close is only logged (plan-goal5 1.6): the volume is gone either way, and alone it
    /// is no sign of damage.
    pub fn close(&mut self, root_id: &str) -> Result<()> {
        let mut open = self.volumes.remove(self.root_index(root_id)?);
        let mut damage = open.damage();
        if let Some(vol) = open.vol.take() {
            let closed = vol.close();
            damage = closed.damage;
            if let Err(e) = closed.result {
                log(Priority::Warn, &format!("{}: {e}", open.title));
            }
        }
        open.log_new(&damage);
        let last = disk(&open.said, &open.device, Access::Closed, &damage);
        lists_of(&self.lists).close(open.list, last);
        Ok(())
    }

    /// One row per volume that is not gone. What is known of its damage comes first in its summary, as the
    /// line may be cut off at its end.
    pub fn roots(&self) -> Vec<RootRow> {
        self.volumes
            .iter()
            .filter(|v| v.gone.is_none())
            .map(|v| {
                let (disk, folders) = self.disk(v);
                let damage = match Said::of(&disk, folders).root {
                    State::NothingMet => None,
                    State::Unread => Some(texts::ROOT_UNREAD),
                    State::Damaged => Some(texts::ROOT_DAMAGED),
                };
                let locked = v.vol.is_none().then_some(LOCKED);
                let parts = damage.into_iter().chain([v.device.as_str()]).chain(locked);
                RootRow {
                    root_id: uuid_text(&v.uuid),
                    title: v.title.clone(),
                    summary: parts.collect::<Vec<_>>().join("; "),
                    document_id: DocId::of_root(v.uuid).to_string(),
                }
            })
            .collect()
    }

    /// Every volume as it is now, for the [`crate::state::Snapshot`], and whether other apps are to be told
    /// more of one than after the last call. Not of one that was opened by this call or is gone: that its
    /// root comes or goes is told by who opens and closes it. Asked after every call, each read of a file
    /// among them.
    pub(crate) fn look(&mut self) -> (Vec<Disk>, bool) {
        let now: Vec<_> = self.volumes.iter().map(|open| self.disk(open)).collect();
        let mut worse = false;
        for (open, (disk, folders)) in self.volumes.iter_mut().zip(&now) {
            let said = Said::of(disk, *folders);
            let before = open.told.replace(said);
            worse |= open.gone.is_none() && before.is_some_and(|before| said.is_worse_than(before));
        }
        (now.into_iter().map(|(disk, _)| disk).collect(), worse)
    }

    /// What is told above the entries of the folder @id, after [`Self::children`] gave them.
    pub(crate) fn warning(&self, id: &str) -> Option<String> {
        let doc = DocId::parse(id)?;
        let open = self.volumes.iter().find(|v| v.uuid == doc.uuid)?;
        open.warning(doc.inum)
    }

    /// @f on the volume of the document @id. An error that says `Gone` marks the volume gone. After
    /// an IO error that does not, the source is read once more ([`PROBE_BYTES`] at 0): one that is
    /// gone now (sticky, block-source.md) makes the error `Gone`. Data known to be damaged stays
    /// that. A timeout is not probed ([`Open::still_reads`]).
    fn on<T>(&mut self, id: &str, f: impl FnOnce(&mut Open, SubvolInum) -> Result<T>) -> Result<T> {
        let doc = DocId::parse(id)
            .ok_or_else(|| AppError::new(Kind::NotFound, format!("{id:?}: no document id")))?;
        let i = self.index(&doc.uuid)?;
        self.on_volume(i, doc.inum, |open, inum| {
            open.may_have_subvolume(inum)?;
            f(open, inum)
        })
    }

    /// @f on the document @inum of the volume `volumes[i]`, as [`Self::on`].
    fn on_volume<T>(
        &mut self,
        i: usize,
        inum: SubvolInum,
        f: impl FnOnce(&mut Open, SubvolInum) -> Result<T>,
    ) -> Result<T> {
        let open = &mut self.volumes[i];
        if let Some(why) = &open.gone {
            return Err(why.clone());
        }
        let begin = open.failed_reads().0;
        let mut result = f(open, inum);
        open.log_damage();
        result = result.map_err(|e| {
            let unsaid = matches!(e.kind, Kind::Io | Kind::Unread);
            if unsaid && open.still_reads(begin) == Err(SourceError::Gone) {
                e.gone()
            } else {
                e
            }
        });
        if let Err(e) = &result
            && e.kind == Kind::Gone
        {
            open.gone = Some(e.clone());
        }
        result
    }

    /// The document @id's row.
    pub fn document(&mut self, id: &str) -> Result<DocRow> {
        self.on(id, Open::document)
    }

    /// The rows of the directory @id's entries that are shown.
    pub fn children(&mut self, id: &str) -> Result<Vec<DocRow>> {
        let rows = self.on(id, Open::children);
        if let Some(doc) = DocId::parse(id)
            && let Ok(i) = self.index(&doc.uuid)
            && let Some(loss) = self.volumes[i].lost_folder(doc.inum, rows.as_ref().err())
        {
            lists_of(&self.lists).add(self.volumes[i].list, loss);
        }
        rows
    }

    /// Whether the document @id is the document @parent or below it (documents-provider.md,
    /// *Trees*), by the directories it was listed in since its volume opened; false for an id
    /// that is not ours, of two volumes, of a volume not open or gone, or not listed.
    pub fn is_child(&self, parent: &str, id: &str) -> bool {
        let (Some(parent), Some(doc)) = (DocId::parse(parent), DocId::parse(id)) else {
            return false;
        };
        self.volumes
            .iter()
            .find(|v| v.uuid == doc.uuid && v.gone.is_none())
            .is_some_and(|v| parent.uuid == doc.uuid && below(&v.known, parent.inum, doc.inum))
    }

    /// What speaks against the document @id, without opening it.
    pub fn doubt(&mut self, id: &str) -> Result<Option<Doubt>> {
        self.on(id, Open::doubt)
    }

    /// The regular file @id opened, if it can be trusted, or with @unverified_too also if it only cannot
    /// be verified ([`admits`]): a new handle, bound to this open of its volume, and its size. In the list
    /// it is either way.
    pub fn open_document(&mut self, id: &str, unverified_too: bool) -> Result<Opened> {
        let mut asked = None;
        let opened = self.on(id, |open, inum| {
            let judged = open.vol()?.errors();
            let shown = open.shown(inum);
            let may_be_file = open.may_be_file(inum, &shown);
            let opened = open.trusted_file(inum, shown, unverified_too);
            let doubted = match &opened {
                Ok(given) => given.doubted.clone(),
                Err(e) => Some(e.clone()),
            };
            if let Some(e) = doubted
                && may_be_file
            {
                let file = open.refused_file(inum, e.kind);
                asked = Some((open.list, file, path(&open.known, file), e));
            }
            let Given { file, size, .. } = opened?;
            Ok((
                Handle {
                    serial: open.serial,
                    inum,
                    list: open.list,
                    file,
                    path: path(&open.known, file),
                    judged,
                    unverified_too,
                },
                size,
            ))
        });
        if let Some((list, file, path, doubted)) = asked {
            self.doubted(list, file, path, opened.as_ref().err().unwrap_or(&doubted));
        }
        let (opened, size) = opened?;
        self.last_handle += 1;
        let handle = self.last_handle;
        self.handles.insert(handle, opened);
        Ok(Opened { handle, size })
    }

    /// The open of @file at @path refused with @e, or given out in spite of it: in the list @list if the
    /// file is one for it.
    fn doubted(&self, list: u64, file: SubvolInum, path: Option<String>, e: &AppError) {
        if is_loss(e.kind) {
            lists_of(&self.lists).add(list, Loss::new(What::File, file, path, e));
        }
    }

    /// The handle @handle, freed (`ProxyRead.onRelease`); `NotFound` if it is not open.
    pub fn release(&mut self, handle: u64) -> Result<()> {
        self.handles
            .remove(&handle)
            .map(|_| ())
            .ok_or_else(|| not_open(handle))
    }

    /// Up to @len bytes from @offset of the document open as @handle: fewer only at its end.
    /// `NotFound` for a handle not open; `Gone` once the volume it was opened on has closed,
    /// whatever has been opened since. If the engine met an error since the file was judged, in this
    /// read too, it is judged again before the bytes are given out: what was sound in memory may have
    /// been read again, and badly. While it cannot be trusted every read is refused, but for one that the
    /// option its handle was opened with [`admits`]. A file of which a read failed, whatever the reason, is
    /// in the list: it was not completely read. So is one found doubtful and given out.
    pub fn read(&mut self, handle: u64, offset: u64, len: usize) -> Result<Vec<u8>> {
        let h = self.handles.get(&handle).cloned();
        let h = h.ok_or_else(|| not_open(handle))?;
        let read = self.read_open(handle, &h, offset, len);
        if let Some(e) = to_list(&read) {
            let loss = Loss::new(What::File, h.file, h.path, e);
            lists_of(&self.lists).add(h.list, loss);
        }
        read.map(|(buf, _)| buf)
    }

    /// As [`Self::read`], @handle being @h; and what was found to speak against the file, if the bytes are
    /// given out all the same.
    fn read_open(
        &mut self,
        handle: u64,
        h: &Handle,
        offset: u64,
        len: usize,
    ) -> Result<(Vec<u8>, Option<AppError>)> {
        let i = self
            .volumes
            .iter()
            .position(|v| v.serial == h.serial)
            .ok_or_else(|| {
                AppError::new(
                    Kind::Gone,
                    format!("handle {handle}: its volume was closed; open the document again"),
                )
            })?;
        let (buf, judged, doubted) = self.on_volume(i, h.inum, |open, inum| {
            let (file, _) = open.file(inum)?;
            let mut buf = vec![0; len];
            let vol = open.vol()?;
            let n = vol
                .read_at(file, offset, &mut buf)
                .map_err(|e| AppError::fs(&e, Kind::Io))?;
            buf.truncate(n);
            let errors = vol.errors();
            let mut doubted = None;
            if errors != h.judged
                && let Some(doubt) = vol.doubt(file).map_err(|e| AppError::fs(&e, Kind::Io))?
            {
                let e = AppError::doubted(&open.doc_id(inum), &doubt);
                if !still_reads_on(h, &doubt) {
                    return Err(e.with_liftable(admits(&doubt)));
                }
                doubted = Some(e);
            }
            Ok((buf, errors, doubted))
        })?;
        if let Some(h) = self.handles.get_mut(&handle) {
            h.judged = judged;
        }
        Ok((buf, doubted))
    }

    /// [`Open::disk`] of @open, with its list.
    fn disk(&self, open: &Open) -> (Disk, State) {
        let (disk, folders) = open.disk();
        let listed = lists_of(&self.lists).listed(open.list);
        (Disk { listed, ..disk }, folders)
    }

    /// Every disk closed and not opened again.
    pub fn closed(&self) -> Vec<Disk> {
        lists_of(&self.lists).closed()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use bcachefs_kernel::os::block_source::{check_geometry, check_range};

    use super::*;

    fn ino(inum: u64) -> SubvolInum {
        SubvolInum { subvol: 1, inum }
    }

    /// Each (inode, directory) as listed, in order.
    fn listed(entries: &[(u64, u64)]) -> HashMap<SubvolInum, Known> {
        let mut known = HashMap::new();
        for &(inum, dir) in entries {
            remember(
                &mut known,
                ino(inum),
                format!("n{inum}").into_bytes(),
                ino(dir),
            );
        }
        known
    }

    #[test]
    fn below_follows_the_listed_directories_up() {
        // The root 1; /a 2, /a/b 3, /a/b/f 4, /c 5, /c/g 6.
        let known = listed(&[(2, 1), (3, 2), (4, 3), (5, 1), (6, 5)]);
        for (ancestor, inum) in [(1, 4), (2, 4), (3, 4), (1, 6), (5, 6), (4, 4), (1, 1)] {
            assert!(
                below(&known, ino(ancestor), ino(inum)),
                "{inum} below {ancestor}"
            );
        }
        for (ancestor, inum) in [(4, 3), (2, 1), (5, 4), (3, 6), (2, 6), (1, 7), (7, 4)] {
            assert!(
                !below(&known, ino(ancestor), ino(inum)),
                "{inum} not below {ancestor}"
            );
        }
        // Another subvolume's inode of the same number is another document.
        let other = SubvolInum { subvol: 2, inum: 4 };
        assert!(!below(&known, ino(1), other));
    }

    #[test]
    fn a_hard_link_is_below_each_directory_it_was_listed_in() {
        // f 4 listed in /a 2, then in /c 5: below both, its name the latest.
        let known = listed(&[(2, 1), (5, 1), (4, 2), (4, 5), (4, 2)]);
        assert!(below(&known, ino(2), ino(4)));
        assert!(below(&known, ino(5), ino(4)));
        let entry = |dir| Entry {
            dir: ino(dir),
            name: b"n4".to_vec(),
        };
        assert_eq!(known[&ino(4)].entries, [entry(2), entry(5)]);
        assert_eq!(*known[&ino(4)].latest(), entry(2));
    }

    #[test]
    fn the_way_has_every_entry_and_those_above_once() {
        // f 4 in /a 2 and in /a/b 3; /c 5 beside them.
        let known = listed(&[(2, 1), (3, 2), (5, 1), (4, 2), (4, 3)]);
        let alone = |_| Vec::new();
        let mut at: Vec<(u64, &[u8])> = way(&known, ino(4), alone)
            .entries
            .iter()
            .map(|e| (e.dir.inum, e.name.as_slice()))
            .collect();
        at.sort();
        assert_eq!(at, [(1, &b"n2"[..]), (2, b"n3"), (2, b"n4"), (3, b"n4")]);
        let none = |inum| way(&known, ino(inum), alone).entries.is_empty();
        assert!(none(1), "the root has none");
        assert!(none(9), "not listed");
    }

    #[test]
    fn a_symlink_listed_as_a_folder_is_a_way_to_it() {
        // /a 2 holds f 4 and the symlink 6 to the root; /c 5 holds the symlink 7 to /a, through the
        // symlink 8 in /c.
        let mut open = one_volume(false).0.volumes.remove(0);
        open.known = listed(&[(2, 1), (4, 2), (5, 1), (6, 2), (7, 5), (8, 5)]);
        for (link, target, passed) in [(6, 1, vec![]), (7, 2, vec![(8, Ino::Symlink)])] {
            let target = (ino(target), Ino::Dir);
            let mut passed: Vec<_> = passed.into_iter().map(|(i, kind)| (ino(i), kind)).collect();
            passed.push(target);
            let link_of = Link {
                target: Some(target),
                passed,
                missed: None,
            };
            open.links.insert(ino(link), link_of);
            open.leading.insert(target.0, vec![ino(link)]);
        }
        let way = way(&open.known, ino(4), |at| open.depends_on(at));
        let at: BTreeSet<u64> = way.at.iter().map(|i| i.inum).collect();
        assert_eq!(at, BTreeSet::from([1, 2, 4, 5, 6, 7, 8]));
        assert_eq!(way.entries.len(), 6, "each entry once");
        // For `is_child` a symlink is no way.
        assert!(!below(&open.known, ino(5), ino(4)));
    }

    #[test]
    fn an_entry_left_out_marks_its_folder_until_a_listing_has_it() {
        let mut open = one_volume(false).0.volumes.remove(0);
        for (entries, why) in [
            (Some(1), "1 of its entries left out: lost"),
            (None, "entries left out, how many is not known: lost"),
        ] {
            open.note_incomplete(ino(2), Some(left_out(entries, DoubtKind::Damaged)));
            let left = &open.incomplete[&ino(2)];
            assert_eq!((left.entries, left.doubt.why.as_str()), (entries, why));
            assert_eq!(open.incomplete.len(), 1);
        }
        open.note_incomplete(ino(2), None);
        assert!(open.incomplete.is_empty());
    }

    fn left_out(entries: Option<u64>, kind: DoubtKind) -> LeftOut {
        LeftOut {
            entries,
            doubt: Doubt::new(kind, "lost"),
        }
    }

    #[test]
    fn what_a_sound_folder_leaves_out_too_is_not_counted() {
        use DoubtKind as D;
        for (doubt, failed, is) in [
            (D::Damaged, true, true),
            (D::Damaged, false, true),
            (D::Unread, true, true),
            (D::Unread, false, false),
            (D::Unverified, true, false),
            (D::Unverified, false, false),
        ] {
            assert_eq!(counts(doubt, failed), is, "{doubt:?}, {failed}");
        }
    }

    #[test]
    fn a_locked_disk_has_no_warning_above_its_folder_and_a_sound_one_nothing_beside_its_name() {
        let (mut r, _, id) = one_volume(false);
        r.volumes[0].note_incomplete(ROOT, Some(left_out(Some(1), DoubtKind::Damaged)));
        assert_eq!(r.warning(&id), None);
        assert_eq!(r.warning("no id"), None);
        assert_eq!(r.roots()[0].summary, format!("d; {LOCKED}"));
    }

    #[test]
    fn what_was_known_before_a_replug_is_beside_the_name_and_a_new_disk_is_no_news() {
        let (mut r, ..) = one_volume(false);
        assert!(!r.look().1, "just opened");
        assert!(!r.look().1, "as before");
        let id = uuid_text(&r.volumes[0].uuid);
        let mut again = one_volume(false).0.volumes.remove(0);
        let mut last = r.look().0.remove(0);
        last.state = DiskState::DamageFound;
        lists_of(&r.lists).close(r.volumes[0].list, last);
        again.list = lists_of(&r.lists).begin(Key::of(&again.said));
        r.volumes = vec![again];
        assert!(!r.look().1, "opened again");
        let root = r.roots().remove(0);
        assert_eq!(root.root_id, id);
        assert_eq!(root.summary, format!("Damaged; d; {LOCKED}"));
    }

    #[test]
    fn only_a_worse_state_of_a_disk_that_is_there_is_news() {
        use State as S;
        let said = |folders, root| Said { folders, root };
        let none = said(S::NothingMet, S::NothingMet);
        for (before, now, worse) in [
            (none, none, false),
            (none, said(S::NothingMet, S::Damaged), true),
            (none, said(S::Unread, S::Unread), true),
            (
                said(S::NothingMet, S::Damaged),
                said(S::Damaged, S::Damaged),
                true,
            ),
            (
                said(S::Unread, S::Damaged),
                said(S::Unread, S::Damaged),
                false,
            ),
            (said(S::Damaged, S::Damaged), none, false),
        ] {
            assert_eq!(now.is_worse_than(before), worse, "{before:?}, {now:?}");
        }
    }

    #[test]
    fn a_failure_of_the_device_is_not_one_of_an_entry() {
        let mut open = one_volume(false).0.volumes.remove(0);
        for kind in [Kind::Gone, Kind::Timeout, Kind::Refused, Kind::Internal] {
            let failed = Some(AppError::new(kind, "failed"));
            assert_eq!(open.doubt_left_out(ino(4), failed).unwrap_err().kind, kind);
        }
    }

    /// A source that answers every read with @gone's answer, and counts the reads.
    struct Probed {
        gone: bool,
        reads: AtomicUsize,
    }

    impl BlockSource for Probed {
        fn size(&self) -> u64 {
            1 << 20
        }

        fn logical_block_size(&self) -> u32 {
            512
        }

        fn read_at(&self, offset: u64, buf: &mut [u8]) -> std::result::Result<(), SourceError> {
            self.reads.fetch_add(1, Ordering::Relaxed);
            check_range(self.size(), offset, buf.len())?;
            if self.gone {
                Err(SourceError::Gone)
            } else {
                Ok(())
            }
        }
    }

    /// A registry of one locked volume on a source that is @gone or not, and its root's id.
    fn one_volume(gone: bool) -> (Registry, Arc<Probed>, String) {
        let source = Arc::new(Probed {
            gone,
            reads: AtomicUsize::new(0),
        });
        check_geometry(source.size(), source.logical_block_size()).expect("a valid source");
        let said = Super {
            label: b"t".to_vec(),
            uuid: [7; 16],
            internal_uuid: [8; 16],
            seq: 1,
            needs_passphrase: true,
            not_shut_down: true,
            check_due: false,
            damage: Damage::default(),
        };
        let mut lists = Lists::default();
        let open = Open {
            serial: 1,
            list: lists.begin(Key::of(&said)),
            uuid: [7; 16],
            title: "t".into(),
            device: "d".into(),
            said,
            source: source.clone(),
            vol: None,
            logged: BTreeSet::new(),
            gone: None,
            known: HashMap::new(),
            links: HashMap::new(),
            leading: HashMap::new(),
            incomplete: HashMap::new(),
            told: None,
        };
        let id = open.doc_id(ROOT);
        let registry = Registry {
            volumes: vec![open],
            opens: 1,
            ..Registry::new(Arc::new(Mutex::new(lists)))
        };
        (registry, source, id)
    }

    /// The kind of @kind's error after `on`, and the number of probes.
    fn after(gone: bool, kind: Kind) -> (Kind, usize, Registry, String) {
        let (mut r, source, id) = one_volume(gone);
        let e = r
            .on(&id, |_, _| Err::<(), _>(AppError::new(kind, "failed")))
            .unwrap_err();
        (e.kind, source.reads.load(Ordering::Relaxed), r, id)
    }

    #[test]
    fn an_io_error_on_a_gone_source_makes_the_volume_gone() {
        for failed in [Kind::Io, Kind::Unread] {
            let (kind, probes, mut r, id) = after(true, failed);
            assert_eq!((kind, probes), (Kind::Gone, 1));
            assert!(r.roots().is_empty(), "a gone volume has no root");
            assert_eq!(r.document(&id).unwrap_err().kind, Kind::Gone);
        }
    }

    #[test]
    fn an_io_error_on_a_source_that_answers_stays_io() {
        let (kind, probes, r, _) = after(false, Kind::Io);
        assert_eq!((kind, probes), (Kind::Io, 1));
        assert_eq!(r.roots().len(), 1);
    }

    #[test]
    fn a_timeout_is_not_probed() {
        let (kind, probes, r, _) = after(true, Kind::Timeout);
        assert_eq!((kind, probes), (Kind::Timeout, 0));
        assert_eq!(r.roots().len(), 1);
    }

    #[test]
    fn gone_without_a_probe_marks_the_volume_gone() {
        let (kind, probes, r, _) = after(false, Kind::Gone);
        assert_eq!((kind, probes), (Kind::Gone, 0));
        assert!(r.roots().is_empty());
    }

    #[test]
    fn a_label_stays_on_its_line_and_in_its_order() {
        let named = |label: &str| {
            let mut open = one_volume(false).0.volumes.remove(0);
            open.said.label = label.into();
            title(&open.said)
        };
        assert_eq!(named("a\nDamage found"), "a\u{fffd}Damage found");
        for c in "\0\t\r\u{1b}\u{7f}\u{85}\u{2028}\u{2029}\u{61c}\u{200e}\u{200f}\u{202a}\u{202e}\u{2066}\u{2069}"
            .chars()
        {
            assert_eq!(named(&format!("a{c}b")), "a\u{fffd}b", "{c:?}");
        }
        for label in ["Fotos 2026", "\u{e4}\u{5d0}\u{5d1} \u{1f4be}", "a-b_c"] {
            assert_eq!(named(label), label);
        }
        assert_eq!(named(""), uuid_text(&[7; 16]));
    }

    #[test]
    fn a_disk_is_locked_until_it_is_gone_and_keeps_what_it_said() {
        let (mut r, ..) = one_volume(false);
        let disk = r.look().0.remove(0);
        assert_eq!((disk.title.as_str(), disk.device.as_str()), ("t", "d"));
        assert_eq!(disk.access, Access::Locked);
        assert!(disk.not_removed_safely);
        assert_eq!(disk.state, DiskState::NoDamageRecorded);
        let (_, _, mut r, _) = after(true, Kind::Io);
        let disk = r.look().0.remove(0);
        assert_eq!(disk.access, Access::Gone("failed".into()));
        assert_eq!(disk.state, DiskState::NoDamageRecorded, "not damage");
    }

    #[test]
    fn a_locked_volume_needs_a_key() {
        let (mut r, source, id) = one_volume(false);
        let inside = id.replace(":4096", ":4097");
        assert_eq!(r.document(&inside).unwrap_err().kind, Kind::KeyNeeded);
        for unverified_too in [false, true] {
            let e = r.open_document(&inside, unverified_too).unwrap_err();
            assert_eq!(e.kind, Kind::KeyNeeded);
        }
        assert!(r.handles.is_empty(), "no handle for a failed open");
        assert!(r.children(&id).unwrap().is_empty());
        assert_eq!(source.reads.load(Ordering::Relaxed), 0, "not probed");
    }

    #[test]
    fn a_handle_not_open_is_refused() {
        let (mut r, _, _) = one_volume(false);
        for handle in [0, 1, u64::MAX] {
            assert_eq!(r.read(handle, 0, 1).unwrap_err().kind, Kind::NotFound);
            let e = r.release(handle).unwrap_err();
            assert_eq!(e.kind, Kind::NotFound, "{e}");
            assert!(e.msg.contains("not open"), "{e}");
        }
    }

    #[test]
    fn a_handle_fails_for_good_once_its_volume_closed() {
        let (mut r, source, root_doc) = one_volume(false);
        let root = root_doc.split(':').next().unwrap();
        // A handle as `open_document` makes it, on the locked volume's open 1.
        r.last_handle = 1;
        r.handles.insert(
            1,
            Handle {
                serial: 1,
                inum: ino(4097),
                list: r.volumes[0].list,
                file: ino(4097),
                path: Some("/f".into()),
                judged: 0,
                unverified_too: false,
            },
        );
        assert_eq!(r.read(1, 0, 1).unwrap_err().kind, Kind::KeyNeeded, "open");
        r.close(root).unwrap();
        let e = r.read(1, 0, 1).unwrap_err();
        assert_eq!(e.kind, Kind::Gone, "{e}");
        // The file was not completely read, and the stick pulled is no damage.
        assert!(r.look().0.is_empty());
        let closed = r.closed().remove(0);
        assert_eq!(closed.access, Access::Closed);
        let counts = closed.listed.unwrap().counts;
        assert_eq!((counts.unread.met, counts.damaged.met), (1, 0));
        assert_eq!(losses(&r).entries[0].path.as_deref(), Some("/f"));
        // The same filesystem open again: another open, the old handle still gone.
        let (again, ..) = one_volume(false);
        r.volumes = again.volumes;
        r.volumes[0].serial = 2;
        let e = r.read(1, 0, 1).unwrap_err();
        assert_eq!(e.kind, Kind::Gone, "{e}");
        assert!(e.msg.contains("open the document again"), "{e}");
        assert_eq!(source.reads.load(Ordering::Relaxed), 0, "not probed");
        r.release(1).unwrap();
        assert_eq!(r.read(1, 0, 1).unwrap_err().kind, Kind::NotFound);
        assert_eq!(r.release(1).unwrap_err().kind, Kind::NotFound);
    }

    #[test]
    fn a_path_goes_up_as_far_as_is_known() {
        // The root 4096; /a 2 holds /a/b 3, that f 4; 6 in 5, which was not listed; 7 and 8 in a loop.
        let known = listed(&[(2, 4096), (3, 2), (4, 3), (6, 5), (7, 8), (8, 7)]);
        for (inum, is) in [
            (4096, Some("/")),
            (2, Some("/n2")),
            (4, Some("/n2/n3/n4")),
            (6, Some("n6")),
            (7, Some("n8/n7")),
            (9, None),
        ] {
            assert_eq!(path(&known, ino(inum)).as_deref(), is, "{inum}");
        }
        // Names of the disk's writer: no text, and more than a path may have.
        let mut known = HashMap::new();
        remember(&mut known, ino(2), b"a\xff".to_vec(), ROOT);
        assert_eq!(path(&known, ino(2)).as_deref(), Some("/a\u{fffd}"));
        for inum in 3..100 {
            remember(&mut known, ino(inum), vec![b'x'; 255], ino(inum - 1));
        }
        let long = path(&known, ino(99)).unwrap();
        assert!(long.len() <= PATH_BYTES && !long.starts_with('/'));
    }

    fn losses(r: &Registry) -> crate::losses::Losses {
        lists_of(&r.lists).losses(1).unwrap()
    }

    #[test]
    fn a_refused_open_is_listed_but_not_for_a_disk_that_is_gone() {
        let (mut r, ..) = one_volume(false);
        let refuse = |inum, kind| {
            let e = AppError::new(kind, "failed");
            r.doubted(1, ino(inum), None, &e);
        };
        for (inum, kind) in [
            (1, Kind::Gone),
            (2, Kind::NotFound),
            (3, Kind::NotADirectory),
            (4, Kind::KeyNeeded),
        ] {
            refuse(inum, kind);
            assert!(losses(&r).entries.is_empty(), "{kind:?}");
        }
        refuse(5, Kind::Damaged);
        refuse(6, Kind::Unverified);
        refuse(7, Kind::Timeout);
        let kinds: Vec<Kind> = losses(&r).entries.iter().map(|e| e.kind).collect();
        assert_eq!(kinds, [Kind::Damaged, Kind::Unverified, Kind::Timeout]);
        let listed = r.look().0.remove(0).listed.unwrap();
        assert_eq!(listed.counts, losses(&r).counts);
    }

    #[test]
    fn the_option_admits_only_unverified_files_whose_whole_way_was_checked() {
        for (kind, admitted) in [
            (DoubtKind::Damaged, false),
            (DoubtKind::Unverified, true),
            (DoubtKind::Unread, false),
        ] {
            let doubt = Doubt::new(kind, "doubted");
            assert_eq!(admits(&doubt), admitted, "{kind:?}");
            let unread = Some(Doubt::new(DoubtKind::Unread, "unread"));
            let both = Doubt::worst(unread, Some(doubt)).unwrap();
            assert!(!admits(&both), "{kind:?}, and something unread");
        }
    }

    #[test]
    fn a_handle_keeps_the_option_of_its_open_when_its_file_becomes_doubtful() {
        let handle = |unverified_too| Handle {
            serial: 1,
            inum: ino(4097),
            list: 1,
            file: ino(4097),
            path: None,
            judged: 0,
            unverified_too,
        };
        let unverified = Doubt::new(DoubtKind::Unverified, "doubted");
        let unchecked = Doubt {
            unchecked: true,
            ..unverified.clone()
        };
        let damaged = Doubt::new(DoubtKind::Damaged, "doubted");
        assert!(still_reads_on(&handle(true), &unverified));
        assert!(!still_reads_on(&handle(false), &unverified));
        for doubt in [unchecked, damaged] {
            for on in [false, true] {
                assert!(!still_reads_on(&handle(on), &doubt), "{doubt:?}, {on}");
            }
        }
    }

    #[test]
    fn a_read_lists_its_failure_and_a_doubt_it_was_given_out_in_spite_of() {
        let e = AppError::new(Kind::Unverified, "doubted");
        assert_eq!(to_list(&Ok((vec![1], None))), None);
        assert_eq!(to_list(&Ok((vec![1], Some(e.clone())))), Some(&e));
        assert_eq!(to_list(&Err(e.clone())), Some(&e));
    }

    #[test]
    fn a_doubt_refuses_a_file_unless_it_is_admitted_and_then_stays_known() {
        let file = (ino(4), 5);
        let doubted = AppError::new(Kind::Unverified, "doubted");
        let none = AppError::new(Kind::NotFound, "none");
        let sound = given(Ok(file), None, false, false).unwrap();
        assert_eq!((sound.file, sound.size), file);
        assert_eq!(sound.doubted, None);
        for on in [false, true] {
            let refused = given(Ok(file), Some(doubted.clone()), false, on);
            assert_eq!(refused, Err(doubted.clone()), "the option does not help");
        }
        let refused = given(Ok(file), Some(doubted.clone()), true, false).unwrap_err();
        assert!(refused.liftable, "the option would");
        let admitted = given(Ok(file), Some(doubted.clone()), true, true).unwrap();
        assert_eq!((admitted.file, admitted.size), file);
        assert_eq!(admitted.doubted, Some(doubted.clone()));
        // No file: refused for the same reason with the option and without.
        for on in [false, true] {
            let e = given(Err(none.clone()), Some(doubted.clone()), true, on).unwrap_err();
            assert_eq!(e, doubted);
            assert!(!e.liftable, "nor would there be one with it");
            assert_eq!(given(Err(none.clone()), None, true, on), Err(none.clone()));
        }
    }

    #[test]
    fn a_folder_is_listed_when_it_misses_entries_or_cannot_be_listed() {
        let mut open = one_volume(false).0.volumes.remove(0);
        open.known = listed(&[(2, 4096)]);
        assert_eq!(open.lost_folder(ino(2), None), None);
        let failed = |kind| AppError::new(kind, "failed");
        for (kind, is) in [
            (Kind::Damaged, true),
            (Kind::Timeout, true),
            (Kind::Gone, false),
            (Kind::NotADirectory, false),
        ] {
            let loss = open.lost_folder(ino(2), Some(&failed(kind)));
            assert_eq!(loss.map(|l| l.kind), is.then_some(kind));
        }
        open.note_incomplete(ino(2), Some(left_out(Some(1), DoubtKind::Unread)));
        let loss = open.lost_folder(ino(2), None).unwrap();
        assert_eq!((loss.what, loss.kind), (What::Folder, Kind::Unread));
        assert_eq!(loss.path.as_deref(), Some("/n2"));
    }

    #[test]
    fn a_link_to_an_unread_file_is_listed_as_the_file() {
        let mut open = one_volume(false).0.volumes.remove(0);
        let link = Link {
            target: Some((ino(4), Ino::File)),
            ..Link::default()
        };
        open.links.insert(ino(6), link);
        assert_eq!(open.refused_file(ino(6), Kind::Timeout), ino(4));
        assert_eq!(open.refused_file(ino(4), Kind::Damaged), ino(4), "no link");
        // The file cannot be judged here, as the volume is locked: nothing says that it is damaged.
        assert_eq!(open.refused_file(ino(6), Kind::Damaged), ino(6));
    }

    #[test]
    fn a_loop_of_directories_ends() {
        // 2 in 3, 3 in 2: never made by a sound filesystem; the walk still ends.
        let known = listed(&[(2, 3), (3, 2), (4, 2)]);
        assert!(below(&known, ino(3), ino(4)));
        assert!(!below(&known, ino(1), ino(4)));
    }
}
