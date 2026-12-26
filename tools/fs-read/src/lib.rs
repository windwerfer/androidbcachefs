// SPDX-License-Identifier: GPL-2.0-only
//! Random access on a bcachefs filesystem through the engine (plan-goal5 S6, docs/gaps.md G25):
//! [`open_engine`] opens it read-only, the one place the engine's open options are made
//! (block-source.md, *Read-only*); a [`Volume`] gives its label and UUID, and by `(subvol, inum)`
//! an inode's [`Stat`], a directory's entries, a file's bytes at any offset and a symlink's
//! target, and at any time whether its answers can be trusted ([`Damage`]). Every call runs on the
//! calling thread, which must be the one that called [`init`] or another the engine knows
//! (docs/pitfalls.md).

use std::cell::RefCell;
use std::ffi::{CString, OsStr, OsString};
use std::fmt;
use std::ops::Range;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;
use std::sync::{Arc, Once};

use bcachefs_kernel::btree::bkey::spos;
use bcachefs_kernel::btree_trans;
use bcachefs_kernel::errcode::{BchError, Errcode};
use bcachefs_kernel::format::{
    Btree, ErrorAction, Key, Sb, SbFieldCrypt, SbFieldExt, SbFieldJournal, SbFieldJournalV2,
};
use bcachefs_kernel::fs::{Fs, OpenFs};
use bcachefs_kernel::opts::OptsGiven;
use bcachefs_kernel::os::bio::{IoBuf, io_buf};
use bcachefs_kernel::os::kernel::WRITE;
use bcachefs_kernel::posix::inode::InodeUnpacked;
use bcachefs_kernel::posix::inode_format::BCACHEFS_ROOT_INO;
use bcachefs_kernel::posix::{dirent, str_hash};
use bcachefs_kernel::sb::io::{DevSpec, read_super_dev};
use bcachefs_kernel::sb::members::sb_member;
use bcachefs_kernel::snapshots::format::BCACHEFS_ROOT_SUBVOL;
use bcachefs_kernel::util::alloc::Flags;
use bcachefs_kernel::util::vstructs::Validated;

mod damage;
mod read;
mod rescue;
mod trust;

use damage::{Before, FailedReads, Mark, Watch, says_node_unreadable};

pub use bcachefs_kernel::os::block_source::NamedSource;
use bcachefs_kernel::os::block_source::SourceError;
pub use bcachefs_kernel::snapshots::subvolume::SubvolInum;
pub use damage::{Damage, Origin, Sign, State};
pub use read::MAX_IO_SIZE;
pub use rescue::{Gaps, Ranges};
pub use trust::{Doubt, DoubtKind};

/// Why a call failed, as far as what is done about it differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// Bytes arrived that are not what was written: a wrong checksum, data that does not decompress,
    /// or data that a writer marked as bad or lost.
    Damaged,
    /// The device answered that it cannot read there: a bad sector.
    Medium,
    /// The device is no longer there.
    Gone,
    /// Anything else, an error that this code does not know among them.
    Other,
}

/// Whether the engine's error @e says that data arrived and is wrong. An error not named here is
/// [`Cause::Other`] or what the device said: never damage by default, and an error all the same.
fn says_damaged(e: BchError) -> bool {
    [
        Errcode::data_read_csum_err,
        Errcode::data_read_retry_csum_err,
        Errcode::decompress,
        Errcode::data_read_decompress_err,
        Errcode::extent_poisoned,
        Errcode::key_type_error,
    ]
    .into_iter()
    .any(|class| e.matches(class))
}

/// What failed, the engine's error if the engine gave one, and what the device said if a read of it
/// failed in the call.
#[derive(Debug, Clone)]
pub struct Error {
    what: String,
    /// @what without the names of files, if it has some.
    unnamed: Option<String>,
    engine: Option<BchError>,
    cause: Cause,
    /// The last one's error, and the cause of all of them.
    device: Option<(Cause, SourceError)>,
}

impl Error {
    fn new(what: impl Into<String>) -> Error {
        Error {
            what: what.into(),
            unnamed: None,
            engine: None,
            cause: Cause::Other,
            device: None,
        }
    }

    fn engine(what: impl Into<String>, e: BchError) -> Error {
        Error {
            what: what.into(),
            unnamed: None,
            engine: Some(e),
            cause: if says_damaged(e) {
                Cause::Damaged
            } else {
                Cause::Other
            },
            device: None,
        }
    }

    /// As [`Error::engine`], of an entry of the directory @dir: @what, its name and the directory.
    fn entry(what: &str, name: &OsStr, dir: SubvolInum, e: BchError) -> Error {
        let dir = format!("in {}:{}", dir.subvol, dir.inum);
        Error {
            unnamed: Some(format!("{what} an entry {dir}")),
            ..Error::engine(format!("{what} {name:?} {dir}"), e)
        }
    }

    /// With what happened in the call that failed: @damaged if what arrived in it is wrong, and
    /// @device, the cause and the error of the reads that failed in it. Damage wins: it was seen,
    /// whatever became of the device then.
    fn met(mut self, damaged: bool, device: Option<(Cause, SourceError)>) -> Error {
        if damaged {
            self.cause = Cause::Damaged;
        }
        if let Some((cause, _)) = &device
            && self.cause != Cause::Damaged
        {
            self.cause = *cause;
        }
        self.device = device.or(self.device);
        self
    }

    pub fn cause(&self) -> Cause {
        self.cause
    }

    /// The text without the names of files, for a log; None if it has none.
    pub fn unnamed(&self) -> Option<String> {
        let what = self.unnamed.clone()?;
        let error = Error {
            what,
            unnamed: None,
            ..self.clone()
        };
        Some(error.to_string())
    }

    /// What the device said, if a read of it failed in the call: the last one's error.
    pub fn device_error(&self) -> Option<&SourceError> {
        self.device.as_ref().map(|(_, e)| e)
    }

    /// Whether it is no failure of the place that was read: the device is gone, did not answer or refused.
    fn is_of_the_device(&self) -> bool {
        let whole = [
            SourceError::Gone,
            SourceError::Timeout,
            SourceError::Refused,
        ];
        self.device_error().is_some_and(|e| whole.contains(e))
    }

    /// The engine's error, if the engine failed (its errno, or a match on its class).
    pub fn engine_error(&self) -> Option<BchError> {
        self.engine
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.what)?;
        if let Some(e) = self.engine {
            write!(f, ": {e}")?;
        }
        match &self.device {
            Some((_, e)) => write!(f, " ({e})"),
            None => Ok(()),
        }
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

/// The engine's process-wide set-up, as the CLI's main() does it: RCU, this thread, the IO
/// backend and the shrinker thread. Once per process; later calls do nothing.
pub fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(bcachefs_kernel::os::shrinker::linux_shrinkers_init);
}

/// The bytes of a sector, the unit of a member's `bucket_size`.
const SECTOR_BYTES: u64 = 512;
/// The largest journal, of all members together, read whole ([`needs_whole_journal`]): the engine
/// holds what it reads in memory, and a journal takes 1/128 of a device by default.
const WHOLE_JOURNAL_MAX: u64 = 64 << 20;

/// Where the journal of the member whose superblock is @sb is on it, in bytes.
fn journal_ranges(sb: &Sb) -> Vec<Range<u64>> {
    let member = sb_member(sb, sb.dev_idx.into());
    let bucket = member.map_or(0, |m| u64::from(m.bucket_size.get())) * SECTOR_BYTES;
    let at = |start: u64, nr: u64| {
        let start = start.saturating_mul(bucket);
        start..start.saturating_add(nr.saturating_mul(bucket))
    };
    match (sb.field::<SbFieldJournalV2>(), sb.field::<SbFieldJournal>()) {
        (Some(v2), _) => {
            let runs = v2.d.iter();
            runs.map(|run| at(run.start.get(), run.nr.get())).collect()
        }
        (None, Some(v1)) => v1.buckets.iter().map(|b| at(b.get(), 1)).collect(),
        (None, None) => Vec::new(),
    }
}

/// Whether the engine is to keep every journal entry it reads (`read_entire_journal`): the
/// filesystem was not shut down, and its journals take @bytes. Needed for a member whose
/// superblock lists no journal (docs/gaps.md G38).
fn needs_whole_journal(clean: bool, bytes: u64) -> bool {
    !clean && bytes <= WHOLE_JOURNAL_MAX
}

/// What the open of the filesystem @label needs of the superblocks of its members @devs, before
/// it: the key that unlocks it ([`key_for`]), what the disk says of itself, and its
/// members. Sets in @opts what depends on that.
fn look_before(
    label: &Path,
    devs: &[DevSpec<'_>],
    opts: &mut OptsGiven,
    passphrase: Option<&[u8]>,
) -> Result<(Option<Key>, Before, Vec<Member>)> {
    let mut supers = Vec::with_capacity(devs.len());
    for dev in devs {
        supers.push(read_super_dev(*dev, opts, None).map_err(|e| {
            Error::engine(format!("reading the superblock of {}", label.display()), e)
        })?);
    }
    let first = supers
        .first()
        .ok_or_else(|| Error::new(format!("{}: no device to open", label.display())))?;
    let key = key_for(label, first.sb().crypt(), passphrase)?;
    let members: Vec<Member> = supers
        .iter()
        .map(|s| Member {
            number: s.sb().dev_idx,
            journal: journal_ranges(s.sb()),
        })
        .collect();
    let journals = members.iter().flat_map(|m| &m.journal);
    let bytes = journals.fold(0, |n: u64, r| n.saturating_add(r.end - r.start));
    if needs_whole_journal(supers.iter().all(|s| s.sb().clean()), bytes) {
        opts.set_read_entire_journal(true);
    }
    let before = supers.iter().map(|s| Before::of(s.sb()));
    Ok((key, Before::newest(before), members))
}

/// Whether a filesystem whose superblock has @crypt needs a passphrase to open: it is encrypted
/// and its key is wrapped under one. A key stored in the clear (`format --encrypted
/// --no_passphrase`) opens without one, as the engine reads it from the superblock.
fn needs_passphrase(crypt: Option<&SbFieldCrypt<Validated>>) -> bool {
    crypt.is_some_and(|c| c.key().is_encrypted())
}

/// The key that unlocks the filesystem @label whose superblock has @crypt: derived from
/// @passphrase with the scrypt parameters there, as `bcachefs unlock` derives it; none when it is
/// not encrypted, or its key is stored in the clear. Encrypted under a passphrase and none given
/// is `no_encryption_key` here, before the open: the engine's open would ask the keyring and then
/// a prompt (systemd-ask-password with no timeout when stdin is /dev/null), which waits.
fn key_for(
    label: &Path,
    crypt: Option<&SbFieldCrypt<Validated>>,
    passphrase: Option<&[u8]>,
) -> Result<Option<Key>> {
    match (crypt, passphrase) {
        (Some(crypt), Some(p)) => crypt
            .derive_passphrase(p)
            .map(Some)
            .map_err(|e| Error::engine(format!("deriving the key of {}", label.display()), e)),
        (None, Some(_)) => Err(Error::new(format!(
            "{}: a passphrase was given, but the image is not encrypted",
            label.display()
        ))),
        (crypt, None) if needs_passphrase(crypt) => Err(Error::engine(
            format!(
                "opening {}: encrypted, and no passphrase was given",
                label.display()
            ),
            Errcode::no_encryption_key.into(),
        )),
        (_, None) => Ok(None),
    }
}

/// The engine opened read-only on @devs, the one place its options are made (block-source.md,
/// *Read-only*): `read_only` and `nochanges`, so no write is asked of a device and nothing is
/// written back; `norecovery`, so the journal's keys are read beside the btrees and no recovery pass
/// runs: we see the disk as it is; `errors`, so that every disk is read under the same one, whatever
/// it has stored; and `read_entire_journal` where [`needs_whole_journal`]. An encrypted filesystem is unlocked with the key derived
/// from @passphrase, handed to the engine's open: no keyring and no prompt is asked (docs/gaps.md
/// G1); without one it is refused ([`key_for`]). @label names the filesystem in errors.
/// @failed has the failed reads of @devs, if they are block sources.
fn open_devs(
    label: &Path,
    devs: &[DevSpec<'_>],
    failed: Option<Arc<FailedReads>>,
    passphrase: Option<&[u8]>,
) -> Result<Engine> {
    let mut opts = OptsGiven::default();
    opts.set_read_only(true);
    opts.set_nochanges(true);
    opts.set_norecovery(true);
    opts.set_errors(ErrorAction::fix_safe);

    let (key, before, members) = look_before(label, devs, &mut opts, passphrase)?;
    let fs = OpenFs::open_devs(devs.iter().copied(), &mut opts, key.as_ref())
        .map_err(|e| Error::engine(format!("opening {}", label.display()), e))?;
    Ok(Engine {
        fs,
        before,
        members,
        failed,
    })
}

/// A device of the filesystem.
struct Member {
    /// The number by which the filesystem's pointers name it.
    number: u8,
    /// Where its journal is, in bytes.
    journal: Vec<Range<u64>>,
}

/// The engine open on a filesystem, for [`Volume::new`], and what the disk said before.
pub struct Engine {
    fs: OpenFs,
    before: Before,
    members: Vec<Member>,
    failed: Option<Arc<FailedReads>>,
}

/// The engine opened read-only on the block sources @devs, the members of one filesystem, named
/// in errors by the first one's name; see [`open_devs`]. An open that fails because a btree node arrived
/// wrong is tried once more, and is [`Cause::Damaged`] if it fails so again: one bad transfer is not
/// damage. Call [`init`] first.
pub fn open_engine(devs: &[NamedSource], passphrase: Option<&[u8]>) -> Result<Engine> {
    let label = devs
        .first()
        .ok_or_else(|| Error::new("no block source to open"))?
        .name
        .to_string_lossy()
        .into_owned();
    let (devs, failed) = damage::noted(devs);
    let specs: Vec<DevSpec> = devs.iter().map(DevSpec::Source).collect();
    twice(|| {
        let begin = failed.mark();
        let opened = open_devs(
            Path::new(&label),
            &specs,
            Some(Arc::clone(&failed)),
            passphrase,
        );
        opened.map_err(|e| {
            let device = failed.since(begin);
            let node = e.engine.is_some_and(damage::says_node_unreadable);
            e.met(node && device.is_none(), device)
        })
    })
}

/// @read, and if it says [`Cause::Damaged`] once more, whose answer counts.
fn twice<T>(mut read: impl FnMut() -> Result<T>) -> Result<T> {
    match read() {
        Err(e) if e.cause == Cause::Damaged => read(),
        read => read,
    }
}

/// The engine opened read-only on the image file @image, which it opens by its path itself; see
/// [`open_devs`]. Call [`init`] first.
pub fn open_engine_path(image: &Path, passphrase: Option<&[u8]>) -> Result<Engine> {
    let dev = CString::new(image.as_os_str().as_bytes())
        .map_err(|_| Error::new(format!("{}: the path has a NUL", image.display())))?;
    open_devs(image, &[DevSpec::Path(&dev)], None, passphrase)
}

/// What a filesystem's superblock says before it is opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Super {
    /// As [`Volume::label`].
    pub label: Vec<u8>,
    /// As [`Volume::uuid`].
    pub uuid: [u8; 16],
    /// Made by the format and never changed, where the other may be: two disks with one @uuid differ in
    /// it, unless one is a copy of the other's bytes.
    pub internal_uuid: [u8; 16],
    /// Rises each time the superblock is written, so with each use by who may write.
    pub seq: u64,
    /// Whether its open needs a passphrase: encrypted, the key wrapped under one. One encrypted
    /// with its key in the clear does not.
    pub needs_passphrase: bool,
    /// Whether it was in use and not shut down when it was last written: a stick pulled out.
    pub not_shut_down: bool,
    /// Whether the disk asks for recovery passes; also after some version changes. The open runs none.
    pub check_due: bool,
    /// The damage it says it has, all of it recorded. Its counts of errors are not looked at: they are
    /// a history.
    pub damage: Damage,
}

impl Super {
    fn of(sb: &Sb) -> Super {
        Super {
            label: sb.label().to_vec(),
            uuid: sb.uuid().into_bytes(),
            internal_uuid: sb.uuid.b,
            seq: sb.seq.get(),
            needs_passphrase: needs_passphrase(sb.crypt()),
            not_shut_down: sb.initialized() && !sb.clean(),
            check_due: sb
                .field::<SbFieldExt>()
                .is_some_and(|ext| !ext.recovery_passes_required.is_empty()),
            damage: Before::of(sb).damage(),
        }
    }
}

/// The superblock of the block source @dev, read with the options of [`open_devs`]: what the disk
/// says, also of a filesystem that may not open without a passphrase (the superblock is not
/// encrypted), and before an open, which edits the engine's copy. Call [`init`] first.
pub fn read_super(dev: &NamedSource) -> Result<Super> {
    let mut opts = OptsGiven::default();
    opts.set_read_only(true);
    opts.set_nochanges(true);
    let (devs, failed) = damage::noted(std::slice::from_ref(dev));
    let sb = read_super_dev(DevSpec::Source(&devs[0]), &mut opts, None).map_err(|e| {
        Error::engine(
            format!("reading the superblock of {}", dev.name.to_string_lossy()),
            e,
        )
        .met(false, failed.since(Mark::default()))
    })?;
    Ok(Super::of(sb.sb()))
}

/// The longest symlink target read: Linux's PATH_MAX, the most symlink() takes (with its NUL). A
/// target is read whole, so a larger size (a corrupt `bi_size`) is an error.
pub const MAX_SYMLINK_BYTES: u64 = 4096;

/// What an inode is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Symlink,
    /// A device node, a FIFO or a socket: nothing to read.
    Other,
}

/// A point in time: seconds and nanoseconds since the epoch, UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timespec {
    pub sec: i64,
    pub nsec: u32,
}

/// An inode's attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stat {
    pub kind: Kind,
    /// Type and permission bits, as `st_mode`.
    pub mode: u32,
    /// In bytes: a file's data, a symlink's target.
    pub size: u64,
    pub mtime: Timespec,
}

/// A directory's entry: its name and the inode it names, in the subvolume the entry leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirEntry {
    pub name: OsString,
    pub inum: SubvolInum,
}

/// What can be had of a directory ([`Volume::list_dir`]).
#[derive(Debug, Default)]
pub struct Listing {
    pub entries: Vec<DirEntry>,
    /// Why entries are missing that are there: one each.
    pub lost: Vec<Error>,
    /// Why parts of it are missing, of which nobody knows how many entries they have, if any.
    pub gaps: Vec<Error>,
}

/// A directory's names, by the engine's readdir; `.` and `..` are not in it.
struct Names {
    names: Vec<Vec<u8>>,
    pos: u64,
}

impl dirent::DirEmit for Names {
    fn pos(&self) -> u64 {
        self.pos
    }

    fn set_pos(&mut self, pos: u64) {
        self.pos = pos;
    }

    fn emit(&mut self, name: &[u8], _pos: u64, _ino: u64, _d_type: dirent::DType) -> bool {
        self.names.push(name.to_vec());
        true
    }
}

/// One engine read for `read_at`: @len bytes (a multiple of the block size) from @start (a
/// multiple of the block size), of which @take bytes from @skip are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Piece {
    start: u64,
    len: usize,
    skip: usize,
    take: usize,
}

/// The engine reads that give the bytes @offset..@end of a file, in blocks of @block bytes, each
/// read at most [`MAX_IO_SIZE`] bytes and starting on a block; @block divides [`MAX_IO_SIZE`].
fn pieces(offset: u64, end: u64, block: u64) -> impl Iterator<Item = Piece> {
    let mut pos = offset;
    std::iter::from_fn(move || {
        if pos >= end {
            return None;
        }
        let start = pos - pos % block;
        let stop = end.min(start.saturating_add(MAX_IO_SIZE as u64));
        let piece = Piece {
            start,
            len: (stop - start).next_multiple_of(block) as usize,
            skip: (pos - start) as usize,
            take: (stop - pos) as usize,
        };
        pos = stop;
        Some(piece)
    })
}

/// The engine's answer @looked to a lookup of @name in the directory @dir: the inode, None if
/// the directory has no such entry (`ENOENT_str_hash_lookup`), or the error. Any other error,
/// another ENOENT among them (an entry whose inode is missing), is an error.
fn found(
    looked: std::result::Result<SubvolInum, BchError>,
    dir: SubvolInum,
    name: &OsStr,
) -> Result<Option<SubvolInum>> {
    match looked {
        Ok(inum) => Ok(Some(inum)),
        Err(e) if e.matches(Errcode::ENOENT_str_hash_lookup) => Ok(None),
        Err(e) => Err(Error::entry("lookup of", name, dir, e)),
    }
}

/// A volume closed.
#[derive(Debug)]
pub struct Closed {
    /// [`Volume::damage`] as it was after the last read, those in the background among them.
    pub damage: Damage,
    /// The engine's answer to the close. An error is no sign of damage by itself: one that is has its
    /// sign in @damage.
    pub result: Result<()>,
}

/// A filesystem opened read-only through the engine, and its one read buffer.
pub struct Volume {
    fs: OpenFs,
    label: Vec<u8>,
    uuid: [u8; 16],
    buf: IoBuf,
    watch: RefCell<Watch>,
    /// The devices given to the open, in that order.
    members: Vec<Member>,
    /// What speaks against every answer: found once, by the open.
    whole: Option<Doubt>,
}

impl Volume {
    /// @engine, from [`open_engine`] or [`open_engine_path`], as a volume; closed if that fails.
    pub fn new(engine: Engine) -> Result<Volume> {
        let Engine {
            fs,
            before,
            members,
            failed,
        } = engine;
        let buf = match io_buf(MAX_IO_SIZE, Flags::empty()) {
            Ok(buf) => buf,
            Err(e) => {
                let alloc = Error::new(format!("a read buffer of {MAX_IO_SIZE} bytes: {e}"));
                return Err(match fs.exit() {
                    Ok(()) => alloc,
                    Err(e) => Error::engine(format!("{alloc}; then closing"), e),
                });
            }
        };
        let (label, uuid) = {
            let sb = fs.sb_lock();
            let sb = sb.sb();
            (sb.label().to_vec(), sb.uuid().into_bytes())
        };
        let watch = Watch::new(before, failed, damage::rootless(&fs));
        let mut vol = Volume {
            fs,
            label,
            uuid,
            buf,
            watch: RefCell::new(watch),
            members,
            whole: None,
        };
        vol.look();
        vol.whole = vol.doubt_of_the_open();
        let whole = vol.whole.as_ref().map(|doubt| doubt.kind);
        if whole == Some(DoubtKind::Unverified) {
            vol.watch.get_mut().journal_wrong();
        }
        Ok(vol)
    }

    /// What is known of the filesystem's damage, up to now: recorded on the disk before the open,
    /// or met by the open and the reads since; and whether a read failed. Asked after a call, its
    /// [`Damage::state`] says whether that call's answer can be trusted. Not a check of the disk:
    /// what no call has read is not known.
    pub fn damage(&self) -> Damage {
        self.look();
        self.watch.borrow().damage().clone()
    }

    /// A number that rises with each error met that may touch an answer judged before
    /// ([`Volume::doubt`]): a btree node that left the memory may be read again, and badly. An error
    /// in a file's data does not count, as the read that meets it fails.
    pub fn errors(&self) -> u64 {
        self.look();
        self.watch.borrow().errors()
    }

    /// How many reads of the devices failed since the open, and the last one's error. None if the engine
    /// opened a path itself.
    pub fn failed_reads(&self) -> (u64, Option<SourceError>) {
        let watch = self.watch.borrow();
        watch.failed().map_or((0, None), FailedReads::seen)
    }

    /// [`Damage::index`] of @damage, this volume's, and what the open met that speaks against every answer. From
    /// [`State::Unread`] on any folder may miss entries.
    pub fn index(&self, damage: &Damage) -> State {
        let whole = self.whole.as_ref().map(|doubt| match doubt.kind {
            DoubtKind::Unread => State::Unread,
            DoubtKind::Unverified | DoubtKind::Damaged => State::Damaged,
        });
        damage.index().max(whole.unwrap_or(State::NothingMet))
    }

    fn look(&self) {
        self.watch.borrow_mut().look(self.engine());
    }

    /// Where a call begins, for [`Volume::noted`].
    fn begin(&self) -> Mark {
        self.watch.borrow().mark()
    }

    /// @result of a call that began at @begin and may have read the disk, any damage it met noted: at
    /// once, so that a device that fails later does not explain it away. An error is told what the
    /// call met. A file's data is judged where it is read ([`Self::read_piece`]).
    fn noted<T>(&self, begin: Mark, result: Result<T>) -> Result<T> {
        self.look();
        result.map_err(|e| self.failed(begin, e))
    }

    /// [`Self::noted`], of the error @e.
    fn failed(&self, begin: Mark, e: Error) -> Error {
        self.look();
        let mut watch = self.watch.borrow_mut();
        let device = watch.failed().and_then(|f| f.since(begin));
        let wrong = |e| watch.nodes_damaged(self.engine(), begin, e);
        let node = device.is_none() && e.engine.is_some_and(wrong);
        let e = e.met(node, device);
        watch.call_failed(&e, node);
        e
    }

    /// The filesystem's label: bytes, as `bcachefs format --fs_label` stored them; may be empty.
    pub fn label(&self) -> &[u8] {
        &self.label
    }

    /// The filesystem's user-visible UUID, as `bcachefs show-super` prints it.
    pub fn uuid(&self) -> [u8; 16] {
        self.uuid
    }

    /// The root directory of the root subvolume.
    pub fn root(&self) -> SubvolInum {
        SubvolInum {
            subvol: BCACHEFS_ROOT_SUBVOL,
            inum: BCACHEFS_ROOT_INO.into(),
        }
    }

    fn engine(&self) -> &Fs {
        &self.fs
    }

    fn inode(&self, inum: SubvolInum) -> Result<InodeUnpacked> {
        trust::find_inode(self.engine(), inum)
            .map_err(|e| Error::engine(format!("inode {}:{}", inum.subvol, inum.inum), e))
    }

    fn stat_of(&self, bi: &InodeUnpacked) -> Stat {
        let mode = bi.bi_mode;
        let kind = if mode.is_dir() {
            Kind::Dir
        } else if mode.is_reg() {
            Kind::File
        } else if mode.is_lnk() {
            Kind::Symlink
        } else {
            Kind::Other
        };
        // The engine's own conversion, with the superblock's time base and precision, as its VFS
        // layer gives st_mtime (fs/vfs/inode.rs).
        let t = self.engine().time_to_timespec(bi.bi_mtime as i64);
        Stat {
            kind,
            mode: mode.0.into(),
            size: bi.bi_size,
            mtime: Timespec {
                sec: t.tv_sec,
                nsec: t.tv_nsec as u32,
            },
        }
    }

    /// The inode @inum, which must be of @kind.
    fn inode_of(&self, inum: SubvolInum, kind: Kind) -> Result<InodeUnpacked> {
        let bi = self.inode(inum)?;
        let is = self.stat_of(&bi).kind;
        if is != kind {
            return Err(Error::new(format!(
                "inode {}:{} is a {is:?}, not a {kind:?}",
                inum.subvol, inum.inum
            )));
        }
        Ok(bi)
    }

    /// The attributes of @inum. Of a folder they may be old ones if its inode has a key of a snapshot that there
    /// is not: that is known as damage then. Of a file [`Volume::doubt`] says it.
    pub fn stat(&self, inum: SubvolInum) -> Result<Stat> {
        let begin = self.begin();
        let stat = self.inode(inum).and_then(|bi| {
            let stat = self.stat_of(&bi);
            if stat.kind == Kind::Dir {
                let (start, end) = (spos(0, inum.inum, 0), spos(0, inum.inum, u32::MAX));
                self.has_stray(Btree::inodes, start, end).map_err(|e| {
                    Error::engine(format!("keys of inode {}:{}", inum.subvol, inum.inum), e)
                })?;
            }
            Ok(stat)
        });
        self.noted(begin, stat)
    }

    /// The entries of the directory @dir, sorted by name. Each is looked up, not taken from
    /// readdir, as lookup gives the `SubvolInum`, crossing into subvolumes. Held in memory whole:
    /// names only, no data. All of them, or an error.
    pub fn read_dir(&self, dir: SubvolInum) -> Result<Vec<DirEntry>> {
        let listing = self.list_dir(dir)?;
        match listing.gaps.into_iter().chain(listing.lost).next() {
            Some(e) => Err(e),
            None => Ok(listing.entries),
        }
    }

    /// The entries of the directory @dir as [`Volume::read_dir`] gives them, as far as they can be had, and why
    /// others cannot. An error if nothing of it can be read, or if the device fails as a whole.
    pub fn list_dir(&self, dir: SubvolInum) -> Result<Listing> {
        let begin = self.begin();
        let mut hash = self.noted(begin, self.dir_hash(dir))?;
        let mut listing = Listing::default();
        let names = self.names(dir, &mut hash, &mut listing)?;
        listing.entries.reserve_exact(names.len());
        for name in names {
            let name = OsString::from_vec(name);
            let begin = self.begin();
            match dirent::lookup(self.engine(), dir, &hash, &name) {
                Ok(inum) => listing.entries.push(DirEntry { name, inum }),
                Err(e) => {
                    let e = self.failed(begin, Error::entry("lookup of", &name, dir, e));
                    if e.is_of_the_device() {
                        return Err(e);
                    }
                    listing.lost.push(e);
                }
            }
        }
        self.look();
        Ok(listing)
    }

    /// The names in the directory @dir, whose hash info is @hash, sorted; and in @listing why others are
    /// missing. The engine's readdir ends at the first entry or node it fails at, so it is asked again from
    /// behind that. An error as in [`Volume::list_dir`].
    fn names(
        &self,
        dir: SubvolInum,
        hash: &mut str_hash::HashInfo<'_>,
        listing: &mut Listing,
    ) -> Result<Vec<Vec<u8>>> {
        let mut names = Names {
            names: Vec::new(),
            pos: 0,
        };
        loop {
            let begin = self.begin();
            let Err(e) = dirent::readdir(self.engine(), dir, hash, &mut names) else {
                break;
            };
            let what = format!("readdir of {}:{}", dir.subvol, dir.inum);
            let failed = self.failed(begin, Error::engine(what, e));
            if failed.is_of_the_device() {
                return Err(failed);
            }
            // Every entry before @names.pos was given: the next one is what it failed at, if it is there.
            let behind = match self.next_entry(dir, names.pos) {
                Ok(Some(at)) => {
                    listing.lost.push(failed);
                    Some(at)
                }
                next => {
                    listing.gaps.push(failed);
                    match next {
                        Err(e) if says_node_unreadable(e) => self.end_of_gap(dir, names.pos),
                        _ => None,
                    }
                }
            };
            match behind.and_then(|at| at.max(names.pos).checked_add(1)) {
                Some(pos) => names.pos = pos,
                None => break,
            }
        }
        if names.names.is_empty() && listing.lost.is_empty() && !listing.gaps.is_empty() {
            return Err(listing.gaps.swap_remove(0));
        }
        // After a gap it would end at the same node, and the folder is known to miss entries.
        if listing.gaps.is_empty() {
            let begin = self.begin();
            let what = format!("entries of {}:{}", dir.subvol, dir.inum);
            let (start, end) = (spos(dir.inum, 0, 0), spos(dir.inum, u64::MAX, u32::MAX));
            let gap = match self.has_stray(Btree::dirents, start, end) {
                Ok(stray) => stray.then(|| {
                    let why = format!("{what}: one is of a snapshot that there is not");
                    Error::new(why).met(true, None)
                }),
                Err(e) => Some(self.failed(begin, Error::engine(what, e))),
            };
            if let Some(e) = gap {
                if e.is_of_the_device() {
                    return Err(e);
                }
                listing.gaps.push(e);
            }
        }
        names.names.sort();
        Ok(names.names)
    }

    /// Where the node of the directory @dir's entries ends that cannot be read, the first from @from on; None
    /// if the directory ends in it, or if that is not known. An entry at that very place, but in the next
    /// node as it is of another snapshot, is left out with it.
    fn end_of_gap(&self, dir: SubvolInum, from: u64) -> Option<u64> {
        if self.lost_root(Btree::dirents) {
            return None;
        }
        let first = self.first_unreadable(Btree::dirents, spos(dir.inum, from, 0));
        let (end, _) = first.ok().flatten()?;
        (end.inode == dir.inum).then_some(end.offset)
    }

    /// The hash info of the directory @dir, which its entries are found by.
    fn dir_hash(&self, dir: SubvolInum) -> Result<str_hash::HashInfo<'_>> {
        let bi = self.inode_of(dir, Kind::Dir)?;
        str_hash::hash_info_init(self.engine(), &bi).map_err(|e| {
            Error::engine(
                format!("hash info of directory {}:{}", dir.subvol, dir.inum),
                e,
            )
        })
    }

    /// The inode the entry @name of the directory @dir names, in the subvolume the entry leads
    /// to, as [`Volume::read_dir`] gives it; None if @dir has no such entry. One lookup by the
    /// name's hash, without reading the directory. If it is there of a snapshot that there is not, that is
    /// known as damage then.
    pub fn lookup(&self, dir: SubvolInum, name: &OsStr) -> Result<Option<SubvolInum>> {
        let begin = self.begin();
        let looked = self.dir_hash(dir).and_then(|hash| {
            let found = found(dirent::lookup(self.engine(), dir, &hash, name), dir, name)?;
            if found.is_none() {
                self.look_for_stray(dir, &hash, name)
                    .map_err(|e| Error::entry("lookup of", name, dir, e))?;
            }
            Ok(found)
        });
        self.noted(begin, looked)
    }

    /// Looks whether the entry @name, which the directory @dir does not have, is there of a snapshot that there
    /// is not: known as damage then. Only at the place its hash says, not where it is if another name has that.
    fn look_for_stray(
        &self,
        dir: SubvolInum,
        hash: &str_hash::HashInfo<'_>,
        name: &OsStr,
    ) -> std::result::Result<(), BchError> {
        let place = {
            let trans = btree_trans!(self.engine());
            trans.lockrestart_do(|t| {
                Ok(dirent::hash(hash, dirent::maybe_casefold(t, hash, name)?))
            })?
        };
        let (start, end) = (spos(dir.inum, place, 0), spos(dir.inum, place, u32::MAX));
        self.has_stray(Btree::dirents, start, end).map(|_| ())
    }

    /// The directory that holds the directory @dir, and @dir's name in it, from what @dir's inode remembers
    /// of its entry: looked up by that name, the entry must lead to @dir, else it is an error. One step up;
    /// the root has none.
    pub fn parent(&self, dir: SubvolInum) -> Result<(SubvolInum, OsString)> {
        let failed = |e| Error::engine(format!("parent of {}:{}", dir.subvol, dir.inum), e);
        let begin = self.begin();
        let remembered = trust::remembered_entry(self.engine(), dir).map_err(failed);
        let (parent, name) = self.noted(begin, remembered)?;
        let leads = match self.lookup(parent, &name)? {
            Some(found) if found == dir => Ok((parent, name)),
            _ => Err(failed(Errcode::ENOENT_dirent_doesnt_match_inode.into())),
        };
        self.noted(begin, leads)
    }

    /// The piece @p of @inum, whose inode is @bi, in the volume's buffer. Data that arrived wrong is read
    /// once more: it is damaged if it is wrong again, else the second answer counts, that the device is
    /// gone among them. How often the engine read it before does not matter.
    fn read_piece(&mut self, inum: SubvolInum, bi: &InodeUnpacked, p: Piece) -> Result<()> {
        twice(|| self.read_once(inum, bi, p))
    }

    /// [`Self::read_piece`], once.
    fn read_once(&mut self, inum: SubvolInum, bi: &InodeUnpacked, p: Piece) -> Result<()> {
        self.look();
        let begin = self.begin();
        let read = read::read(&self.fs, inum, p.start, bi, &mut self.buf[..p.len]);
        self.look();
        read.map_err(|e| {
            let watch = self.watch.borrow();
            let device = watch.failed().and_then(|f| f.since(begin));
            e.met(watch.data_damaged_since(begin), device)
        })
    }

    /// @buf filled from the bytes @offset.. of @inum, whose inode is @bi, up to @end; the number
    /// of bytes. The engine reads whole blocks into the volume's buffer.
    fn read_range(
        &mut self,
        inum: SubvolInum,
        bi: &InodeUnpacked,
        offset: u64,
        end: u64,
        buf: &mut [u8],
    ) -> Result<usize> {
        let mut done = 0;
        for p in pieces(offset, end, self.fs.block_bytes()) {
            self.read_piece(inum, bi, p)?;
            buf[done..done + p.take].copy_from_slice(&self.buf[p.skip..p.skip + p.take]);
            done += p.take;
        }
        Ok(done)
    }

    /// The regular file @inum's bytes from @offset into @buf: as many as @buf holds or the file
    /// has past @offset (0 at or past its end); holes read as zeroes. Any offset and length.
    pub fn read_at(&mut self, inum: SubvolInum, offset: u64, buf: &mut [u8]) -> Result<usize> {
        let begin = self.begin();
        let read = self.inode_of(inum, Kind::File).and_then(|bi| {
            let end = bi.bi_size.min(offset.saturating_add(buf.len() as u64));
            self.read_range(inum, &bi, offset, end, buf)
        });
        self.noted(begin, read)
    }

    /// The symlink @inum's target: its data, as long as its size, at most [`MAX_SYMLINK_BYTES`]. No
    /// target has a NUL: one that does is an error.
    pub fn read_link(&mut self, inum: SubvolInum) -> Result<OsString> {
        let begin = self.begin();
        let target = self.target(inum);
        self.noted(begin, target)
    }

    fn target(&mut self, inum: SubvolInum) -> Result<OsString> {
        let bi = self.inode_of(inum, Kind::Symlink)?;
        let len = bi.bi_size;
        if len == 0 {
            return Err(Error::new(format!(
                "symlink {}:{}: it has no target",
                inum.subvol, inum.inum
            )));
        }
        if len > MAX_SYMLINK_BYTES {
            return Err(Error::new(format!(
                "symlink {}:{}: a target of {len} bytes is over the {MAX_SYMLINK_BYTES} read",
                inum.subvol, inum.inum
            )));
        }
        let mut target = vec![0; len as usize];
        self.read_range(inum, &bi, 0, len, &mut target)?;
        if let Some(end) = target.iter().position(|&b| b == 0) {
            return Err(Error::new(format!(
                "symlink {}:{}: the target ends after {end} of its {len} bytes",
                inum.subvol, inum.inum
            )));
        }
        Ok(OsString::from_vec(target))
    }

    /// The sectors the engine has written to the devices since the open, as it counts them
    /// (`io_done`, every data type): 0 on a read-only open.
    pub fn sectors_written(&self) -> u64 {
        self.engine()
            .members()
            .map(|ca| ca.io_done.sum().sectors[WRITE].iter().sum::<u64>())
            .sum()
    }

    /// The engine stopped, which ends the reads in the background, looked at once more, and closed.
    pub fn close(self) -> Closed {
        let stopped = self.fs.stop();
        let damage = self.damage();
        let result = stopped.and(self.fs.exit());
        Closed {
            damage,
            result: result.map_err(|e| Error::engine("closing the filesystem", e)),
        }
    }
}

#[cfg(test)]
mod tests;
