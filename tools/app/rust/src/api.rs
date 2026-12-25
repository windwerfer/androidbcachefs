// SPDX-License-Identifier: GPL-2.0-only
//! The library's calls, without JNI: each runs on the engine thread (tools/android-glue's
//! `run`), where the one [`Registry`] lives; the JNI exports (`jni`) wrap them.

use std::cell::RefCell;
use std::ffi::CString;
#[cfg(any(target_os = "android", target_os = "linux"))]
use std::os::fd::BorrowedFd;
use std::path::Path;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use abfs_android_glue::{Failure as Stopped, Priority, kept, log, poisoned};
use abfs_block_source::{FileSource, OpenError as FileOpenError};
use abfs_fs_read::{Damage, Doubt, NamedSource};
use abfs_ui::egui::ThemePreference;
use abfs_ui::texts;

use crate::error::{AppError, Kind, Result};
use crate::losses::{Lists, Losses, Part, locked};
use crate::news::News;
use crate::notices::{Notice, Notices};
pub use crate::registry::Opened;
use crate::registry::{Refused, Registry};
use crate::report::{self, Form};
use crate::rescue::{Rescue, Switches, locked as switches_of};
use crate::rows::{Table, doc_table, root_table};
use crate::settings::{self, Asked, Settings};
use crate::state::{Failure, Refusals, Snapshot};

/// The lists of losses: held only to add to them or to copy one, never over an engine call.
static LISTS: LazyLock<Arc<Mutex<Lists>>> = LazyLock::new(Arc::default);

/// The rescue places that are on. Kept nowhere: none is on after a restart.
static RESCUES: LazyLock<Arc<Switches>> = LazyLock::new(Arc::default);

/// That a disk is known to be worse than was told, or that a rescue place came, went or shows other files.
static WORSE: News = News::new();

/// What Android shows of the disks while other apps are in front, and that it may have to be another now.
static NOTICES: Mutex<Notices> = Mutex::new(Notices::NONE);
static NOTICES_NEWS: News = News::new();

thread_local! {
    /// The open volumes: used on the engine thread only.
    static REGISTRY: RefCell<Registry> =
        RefCell::new(Registry::new(Arc::clone(&LISTS), Arc::clone(&RESCUES)));
}

/// What the screen shows: held only to copy it or to put a new part in, never over an engine call.
static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot {
    opening: Vec::new(),
    disks: Vec::new(),
    closed: Vec::new(),
    failure: None,
    stopped: None,
    settings: Settings::DEFAULT,
    unsaved: false,
    refused: Refusals::NONE,
    rescues: Vec::new(),
});

fn notices() -> MutexGuard<'static, Notices> {
    NOTICES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether @e is a refusal that there is a warning about: counted for that, and for the notification that
/// leads to it.
fn refused(e: &AppError) -> bool {
    let counts = shown().refused.count(e);
    if counts {
        NOTICES_NEWS.tell();
    }
    counts
}

fn shown() -> MutexGuard<'static, Snapshot> {
    SNAPSHOT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// @f on the registry, on the engine thread, and the disks as they are after it put in the snapshot,
/// before the caller has its answer, and told if one is worse; a panic there is `Internal` and poisons
/// the engine.
fn on_engine<T: Send + 'static, E: From<AppError> + Send + 'static>(
    f: impl FnOnce(&mut Registry) -> std::result::Result<T, E> + Send + 'static,
) -> std::result::Result<T, E> {
    let done = abfs_android_glue::run(move || {
        REGISTRY.with_borrow_mut(|r| {
            let answer = f(r);
            let ((disks, worse), closed) = (r.look(), r.closed());
            let offers = r.offers();
            let others = {
                let mut shown = shown();
                let others = shown.disks != disks || shown.rescues != offers;
                (shown.disks, shown.closed, shown.rescues) = (disks, closed, offers);
                others
            };
            if worse {
                WORSE.tell();
            }
            if others {
                NOTICES_NEWS.tell();
            }
            answer
        })
    });
    if done.is_err() {
        // Nothing may be read any more.
        NOTICES_NEWS.tell();
    }
    done.map_err(AppError::from)?
}

/// @result of a step of an open of @device, its outcome remembered for the screen: see [`noted`].
fn remembered<T>(device: &str, result: std::result::Result<T, Refused>) -> Result<T> {
    noted(&mut shown().failure, device, result)
}

/// @result, its failure kept in @slot, or @slot emptied if it is Ok: a step that succeeds clears
/// an earlier open's failure, and the open's last step leaves its own outcome.
fn noted<T>(
    slot: &mut Option<Failure>,
    device: &str,
    result: std::result::Result<T, Refused>,
) -> Result<T> {
    *slot = None;
    result.map_err(|refused| {
        *slot = Some(match refused.disk {
            Some(disk) => Failure::Disk(*disk),
            None => Failure::other(refused.error.unnamed(), device),
        });
        refused.error
    })
}

/// A device in the snapshot as being opened, as long as this lives.
struct Opening(String);

impl Opening {
    fn new(device: &str) -> Opening {
        shown().opening.push(device.to_string());
        Opening(device.to_string())
    }
}

impl Drop for Opening {
    fn drop(&mut self) {
        let mut shown = shown();
        if let Some(at) = shown.opening.iter().position(|d| *d == self.0) {
            shown.opening.remove(at);
        }
    }
}

/// The filesystem on @dev opened read-only and registered, named @device in its root's summary;
/// its root id; logged, as the one sign of an open over adb.
pub fn open_source(dev: NamedSource, device: String) -> Result<String> {
    let _opening = Opening::new(&device);
    register(dev, device)
}

/// As [`open_source`], in an open already shown.
fn register(dev: NamedSource, device: String) -> Result<String> {
    let shown = device.clone();
    let root = remembered(&shown, on_engine(move |r| r.open(dev, &device)))?;
    log(Priority::Info, &format!("{shown}: opened, root {root}"));
    Ok(root)
}

/// The USB mass-storage device open on @fd (the caller's, neither kept nor closed: `Usbfs`
/// duplicates it), named by Android's @device: its interface and endpoints found in its
/// descriptors, LUN 0 read as a disk, its filesystem opened and registered; its root id.
#[cfg(any(target_os = "android", target_os = "linux"))]
pub fn open_usb(fd: BorrowedFd<'_>, device: &str) -> Result<String> {
    use abfs_block_source::usb::disk::UsbDisk;
    use abfs_block_source::usb::usbfs::Usbfs;
    use bcachefs_kernel::os::block_source::Aligned;

    use crate::error::source_kind;

    let name = format!("usb:{device}");
    let _opening = Opening::new(&name);
    let at = |kind, e: &dyn std::fmt::Display| AppError::new(kind, format!("{name}: {e}"));
    let disk = Usbfs::open(fd, &name)
        .map_err(|e| at(usbfs_kind(&e), &e))
        .and_then(|transport| UsbDisk::open(transport, &name).map_err(|e| at(init_kind(&e), &e)))
        .and_then(|disk| Aligned::new(disk).map_err(|e| at(source_kind(&e), &e)));
    let source = remembered(&name, disk.map_err(Refused::from))?;
    let dev = NamedSource {
        name: CString::new(name.clone())
            .map_err(|_| AppError::new(Kind::Unsupported, "the USB device's name has a NUL"))?,
        source: Arc::new(source),
    };
    register(dev, name)
}

/// The USB device that Android calls @device is there and was not opened: the user did not allow it, or,
/// if it was @allowed, Android gave no connection to it. Logged, and shown as the last failure. Waits for no
/// engine call.
pub fn not_opened(device: &str, allowed: bool) {
    let name = format!("usb:{device}");
    let e = AppError::new(Kind::Refused, not_opened_text(&name, allowed));
    e.log();
    shown().failure = Some(Failure::other(e.unnamed(), &name));
}

fn not_opened_text(name: &str, allowed: bool) -> String {
    let why = if allowed {
        "Android gave no connection to the device"
    } else {
        "access to the device was not allowed"
    };
    format!("{name}: {why}")
}

/// The kind of a failure to open a USB connection as a mass-storage transport.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn usbfs_kind(e: &abfs_block_source::usb::usbfs::OpenError) -> Kind {
    use abfs_block_source::usb::usbfs::OpenError;
    match e {
        OpenError::Dup(_) | OpenError::Descriptors(_) => Kind::Io,
        OpenError::Interface(_) | OpenError::AltSetting { .. } => Kind::Unsupported,
        OpenError::Disconnect { .. } | OpenError::Claim { .. } => Kind::Refused,
    }
}

/// The kind of a failure to open a mass-storage transport as a disk.
#[cfg(any(target_os = "android", target_os = "linux"))]
fn init_kind(e: &abfs_block_source::usb::disk::InitError) -> Kind {
    use abfs_block_source::usb::disk::InitError;
    match e {
        InitError::Command { error, .. } => crate::error::source_kind(error),
        InitError::Answer { .. } => Kind::Unsupported,
    }
}

/// The image file @name in the directory @dir (the app's files directory) opened read-only and its
/// filesystem registered, named `image:NAME`; its root id. @name is a plain file name: no `/`,
/// not `.` or `..`, not empty. For the debug build's image root only (decision E11; its JNI call
/// is built with the feature `debug-image`).
pub fn open_image(dir: &Path, name: &str) -> Result<String> {
    check_image_name(name)?;
    let device = format!("image:{name}");
    let source = FileSource::open(&dir.join(name)).map_err(|e| {
        let kind = match &e {
            FileOpenError::Io(..) => Kind::NotFound,
            FileOpenError::NotRegularFile(_) => Kind::Unsupported,
            FileOpenError::Geometry(..) => Kind::Geometry,
        };
        AppError::new(kind, format!("{device}: {e}"))
    });
    let dev = NamedSource {
        name: CString::new(device.clone())
            .map_err(|_| AppError::new(Kind::Unsupported, "the image's name has a NUL"))?,
        source: Arc::new(remembered(&device, source.map_err(Refused::from))?),
    };
    open_source(dev, device)
}

/// Ok if @name names a file in the files directory itself.
fn check_image_name(name: &str) -> Result<()> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\0') {
        return Err(AppError::new(
            Kind::Unsupported,
            format!("image {name:?}: a plain file name in the app's files directory only"),
        ));
    }
    Ok(())
}

/// The volume @root_id closed and its root removed; logged, as the one sign of it over adb.
pub fn close(root_id: String) -> Result<()> {
    let shown = root_id.clone();
    on_engine(move |r| r.close(&root_id))?;
    log(Priority::Info, &format!("root {shown}: closed"));
    Ok(())
}

/// What is known of the damage of the volume @root_id, up to now; asked after a call, its `state()`
/// says whether the answer can be trusted. For Rust only: no JNI call has it. The screen has it as the
/// disk's state ([`snapshot`]), other apps as words in the [`roots`] and above the [`children`].
pub fn damage(root_id: String) -> Result<Damage> {
    on_engine(move |r| r.damage(&root_id))
}

/// What speaks against the document @id, a file or a folder, without opening it: None if it can be
/// trusted as far as is known without reading its data. A file with a doubt does not [`open`], unless
/// [`set_unverified_too`] lets it; a folder still lists. For Rust only, as [`damage`].
pub fn doubt(id: String) -> Result<Option<Doubt>> {
    on_engine(move |r| r.doubt(&id))
}

/// Waits until a disk is known to be damaged or unread where that was not told before, or more so: the
/// words in the [`roots`] and above the [`children`] of its folders are then others. Also until
/// [`set_rescue`] changed something. What comes before the next wait counts once, and a disk at most a few
/// times, as its state only gets worse. False: nothing
/// within @limit; without one it waits on. Waits for no engine call; for one thread.
pub fn wait_for_worse(limit: Option<Duration>) -> bool {
    WORSE.wait(limit)
}

/// The next notification that is to be shown, changed or removed: waits until there is one, at most for @limit
/// without news if there is a limit; None: none within it. For one thread, which has each shown before it asks again; two of
/// them come at least [`PACE`](crate::notices::PACE) apart. Waits for no engine call.
pub fn wait_for_notice(limit: Option<Duration>) -> Option<Notice> {
    let rest = notices().rest(Instant::now());
    std::thread::sleep(rest);
    loop {
        let shown = snapshot();
        let (notice, held) = {
            let (mut notices, now) = (notices(), Instant::now());
            (notices.next(&shown, now), notices.held(now))
        };
        if notice.is_some() {
            return notice;
        }
        // One that is held back is due without any news.
        let held = held.filter(|held| limit.is_none_or(|limit| *held <= limit));
        if !NOTICES_NEWS.wait(held.or(limit)) && held.is_none() {
            return None;
        }
    }
}

/// Whether the app's own screen is @in_front: a refused file has its warning there, and no notification. Once
/// it is, the notification of the disks is given again, as Android may have refused it before. Waits
/// for no engine call.
pub fn front(in_front: bool) {
    let refused = shown().refused;
    notices().front(in_front, refused);
    NOTICES_NEWS.tell();
}

/// The user is asked whether the app may show notifications: once more at most, if there is no answer.
pub fn notices_asked() {
    settings::change(|settings| settings.notices_asked = settings.notices_asked.once_more());
}

/// The user has answered that, whatever the answer: never again.
pub fn notices_answered() {
    settings::change(|settings| settings.notices_asked = Asked::Done);
}

/// A row per open volume, in @projection (null: the default columns). Its summary begins with the damage
/// known of the disk, that in the data of files among it.
pub fn roots(projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| Ok(root_table(&r.roots(), projection.as_deref())))
}

/// The document @id's row, in @projection.
pub fn document(id: String, projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| Ok(doc_table(&[r.document(&id)?], projection.as_deref())))
}

/// The rows of the directory @id's entries that are shown, in @projection, with a warning if some may be
/// missing or wrong: entries of it were left out, or the disk's index is damaged or could not be read whole.
pub fn children(id: String, projection: Option<Vec<String>>) -> Result<Table> {
    on_engine(move |r| {
        let rows = r.children(&id)?;
        Ok(Table {
            warning: r.warning(&id),
            ..doc_table(&rows, projection.as_deref())
        })
    })
}

/// Whether the document @id is the document @parent or below it (`Provider.isChildDocument`,
/// documents-provider.md, *Trees*): false for any id that is not of the same open volume, or
/// not listed since it opened. Never reads the disk.
pub fn is_child(parent: String, id: String) -> Result<bool> {
    on_engine(move |r| Ok(r.is_child(&parent, &id)))
}

/// `"r"`, the one mode a document opens in (documents-provider.md, *Read-only behaviour*).
pub fn check_mode(mode: &str) -> Result<()> {
    match mode {
        "r" => Ok(()),
        _ => Err(AppError::new(
            Kind::Unsupported,
            format!("mode {mode:?}: documents open read-only, mode \"r\" only"),
        )),
    }
}

/// The app's files directory is @dir: the settings kept there hold from now on. Called once, before the
/// first file is opened. Waits for no engine call.
pub fn start(dir: &Path) {
    settings::start(dir);
}

/// The appearance of the screens, kept with the settings.
pub fn set_appearance(appearance: ThemePreference) {
    settings::change(|settings| settings.appearance = appearance);
}

/// The option "Open unverified files too" (plan-damage D12), off unless the kept settings have it on. While it is @on,
/// a file that would be refused as `Unverified` opens under its own name, unless not all of the way to it
/// could be checked ([`Doubt::unchecked`]); one that is `Damaged` or `Unread` never does. [`doubt`],
/// the counts and [`losses`] are the same with it. An [`open`] goes by what it is when the open begins on
/// the engine thread, and its handle stays with that until its release, also if its file becomes doubtful only
/// after the option was switched off. Waits for no engine call; any thread may call it. For Rust only, as
/// [`damage`]; its text is
/// [`ABOUT_UNVERIFIED_TOO`](abfs_ui::texts::ABOUT_UNVERIFIED_TOO).
pub fn set_unverified_too(on: bool) {
    if settings::change(|settings| settings.unverified_too = on) {
        NOTICES_NEWS.tell();
        let is = if on { "on" } else { "off" };
        log(
            Priority::Info,
            &format!("the option to open unverified files too: {is}"),
        );
    }
}

/// The rescue place of the disk open as @open, an [`Offer`](crate::rescue::Offer) of the [`snapshot`]: as
/// @rescue has it, or None: off. While it is on, other apps have a second root for the disk ([`roots`]), with
/// ids that the disk's own root does not take, and the other way round. There a damaged file is given out with
/// zeroes for what cannot be had, and [`losses`] say how much that is; the normal place refuses it as before.
/// It goes off when the disk is closed and is never kept. A file already open there reads on until its
/// release or the close. False: no such disk is open, or it is not one that can have it. Waits for no engine
/// call; any thread may call it. For Rust only, as [`damage`].
pub fn set_rescue(open: u64, rescue: Option<Rescue>) -> bool {
    if !shown().rescues.iter().any(|offer| offer.open == open) {
        return false;
    }
    let before = match rescue {
        Some(rescue) => switches_of(&RESCUES).insert(open, rescue),
        None => switches_of(&RESCUES).remove(&open),
    };
    if before != rescue {
        let is = match rescue {
            Some(Rescue { all: true, .. }) => "on, with all files",
            Some(_) => "on",
            None => "off",
        };
        log(
            Priority::Info,
            &format!("the rescue of damaged files: {is}"),
        );
        WORSE.tell();
    }
    true
}

/// The regular file @id opened in @mode: a handle bound to this open of its volume, for [`read`]
/// and [`release`], and its size. One that cannot be trusted ([`doubt`]) is refused as `Damaged`,
/// `Unverified` or `Unread`: no handle, no byte. [`set_unverified_too`] changes that for `Unverified`. If there
/// is a warning about it on the app's screen, the error's message, which the other app may show, names the app.
/// One of the rescue place ([`set_rescue`]) is given out as its name there says.
pub fn open(id: String, mode: &str) -> Result<Opened> {
    check_mode(mode)?;
    let opened = on_engine(move |r| r.open_document(&id, settings::now().0.unverified_too));
    opened.map_err(|e| {
        if refused(&e) {
            e.and(texts::APP_TELLS_MORE)
        } else {
            e
        }
    })
}

/// The refusal @e of a read. A handle stays with the option it was opened with: the file must be opened
/// again, and if the option is @on by now, that is all it takes.
fn of_open_file(e: AppError, on: bool) -> AppError {
    if !e.liftable {
        return e;
    }
    e.and(texts::OPEN_AGAIN).with_liftable(!on)
}

/// Up to @len bytes from @offset of the document open as @handle; fewer only at its end. `Gone`
/// once the volume it was opened on has closed, also after the same filesystem opens again.
pub fn read(handle: u64, offset: u64, len: usize) -> Result<Vec<u8>> {
    let read = on_engine(move |r| r.read(handle, offset, len));
    read.map_err(|e| {
        let e = of_open_file(e, settings::now().0.unverified_too);
        refused(&e);
        e
    })
}

/// The handle @handle freed; `NotFound` if it is not open.
pub fn release(handle: u64) -> Result<()> {
    on_engine(move |r| r.release(handle))
}

/// What the app knows of its disks, as of the last call that ended. Does not wait for the engine, so
/// not for a disk being opened either.
pub fn snapshot() -> Snapshot {
    let stopped = poisoned().map(|first| Stopped::Poisoned(first.clone()).unnamed());
    let (settings, unsaved) = settings::now();
    let mut now = shown().clone();
    let on = switches_of(&RESCUES);
    for offer in &mut now.rescues {
        offer.on = on.get(&offer.open).copied();
    }
    drop(on);
    Snapshot {
        stopped,
        settings,
        unsaved,
        ..now
    }
}

/// The files and folders refused, not completely read or not verified so far, of the disk whose
/// [`Listed`](crate::losses::Listed) in the [`snapshot`] names @list: open, gone or closed. None if that
/// list is no longer kept. Waits for no engine call, as [`snapshot`].
pub fn losses(list: u64) -> Option<Losses> {
    locked(&LISTS).losses(list)
}

/// At most @most entries of it from @first on, for a screen that shows a page: see [`losses`].
pub fn losses_part(list: u64, first: usize, most: usize) -> Option<Part> {
    locked(&LISTS).part(list, first, most)
}

/// The text for the app's screen: every disk and its state, and the last failure to open one.
pub fn status() -> String {
    snapshot().text()
}

/// The report: what the app and the system are, every disk and its state, and the log. Waits for no
/// engine call, as [`snapshot`].
pub fn report(form: Form) -> String {
    report::text(form, &snapshot(), &kept())
}

/// As [`report`], but short enough to be handed to another app.
pub fn report_to_share(form: Form) -> String {
    report::to_share(form, &snapshot(), &kept())
}

/// The name of the file [`write_report`] makes.
pub const REPORT: &str = "report.txt";

/// The full [`report`] as the file [`REPORT`] in @dir, the app's files directory, whole or not at all: if
/// it fails, there is no older one either that could be taken for it. For tests over adb (decision of
/// 2026-12-22, Q4), so of the debug build only, as [`open_image`].
pub fn write_report(dir: &Path) -> Result<()> {
    let at = |e: std::io::Error| AppError::new(Kind::Io, format!("{REPORT}: {e}"));
    let (path, new) = (dir.join(REPORT), dir.join(format!("{REPORT}.new")));
    if let Err(e) = std::fs::remove_file(&path)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        return Err(at(e));
    }
    std::fs::write(&new, report(Form::Full)).map_err(at)?;
    std::fs::rename(&new, path).map_err(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{Access, Disk, DiskState};

    #[test]
    fn image_names_stay_in_the_files_directory() {
        for bad in ["", ".", "..", "../smoke.img", "a/b", "/smoke.img", "a\0b"] {
            assert_eq!(
                check_image_name(bad).unwrap_err().kind,
                Kind::Unsupported,
                "{bad:?}"
            );
        }
        for good in ["smoke.img", "..img", "a b.img"] {
            check_image_name(good).unwrap();
        }
    }

    #[test]
    fn the_option_is_off_until_it_is_set_and_shown_as_it_is() {
        assert!(
            !snapshot().settings.unverified_too,
            "off when the process starts"
        );
        for on in [true, true, false] {
            std::thread::spawn(move || set_unverified_too(on))
                .join()
                .expect("set by another thread");
            assert_eq!(snapshot().settings.unverified_too, on);
            assert!(snapshot().unsaved, "no directory was given");
        }
    }

    #[test]
    fn a_file_open_from_before_the_option_is_to_be_opened_again() {
        let refused = AppError::new(Kind::Unverified, "why").with_liftable(true);
        let mut counted = Refusals::default();
        for (on, warns) in [(false, true), (true, false)] {
            let e = of_open_file(refused.clone(), on);
            assert_eq!(e.msg, format!("why. {}", texts::OPEN_AGAIN));
            assert_eq!(counted.count(&e), warns, "on: {on}");
        }
        assert_eq!((counted.unverified, counted.unchecked), (1, 0));
        // Opening it again would not help.
        let other = AppError::new(Kind::Unverified, "why");
        assert_eq!(of_open_file(other.clone(), true), other);
    }

    /// @f wakes the thread that waits for the next notification, each time. Another test may tell news at the
    /// same moment, but not at that of every round; only here is it taken, by one test at a time.
    fn assert_wakes_the_notices(f: impl Fn()) {
        const ROUNDS: usize = 50;
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        for round in 0..ROUNDS {
            NOTICES_NEWS.wait(Some(Duration::ZERO));
            f();
            assert!(NOTICES_NEWS.wait(Some(Duration::ZERO)), "round {round}");
        }
    }

    #[test]
    fn another_list_of_disks_wakes_the_notices() {
        let disk = Disk {
            root_id: "id".into(),
            title: "Stick".into(),
            device: "usb:1".into(),
            size: 4096,
            access: Access::Open,
            state: DiskState::NoDamageRecorded,
            not_removed_safely: false,
            listed: None,
        };
        // In the snapshot, but no longer in the registry: as after a close.
        assert_wakes_the_notices(|| {
            shown().disks = vec![disk.clone()];
            on_engine(|_| Ok::<_, AppError>(())).expect("the engine");
            assert_eq!(shown().disks, []);
        });
    }

    #[test]
    fn a_refusal_wakes_the_notices() {
        let e = AppError::new(Kind::Unverified, "why").with_liftable(true);
        assert_wakes_the_notices(|| assert!(refused(&e)));
    }

    #[test]
    fn a_failure_is_kept_until_a_success() {
        let mut slot = None;
        let first = Refused::from(AppError::new(Kind::Io, "usb:1: first"));
        let e = noted::<()>(&mut slot, "usb:1", Err(first)).unwrap_err();
        assert_eq!(e.kind, Kind::Io);
        assert_eq!(slot, Some(Failure::other("first", "usb:1")));
        assert_eq!(noted(&mut slot, "usb:1", Ok(3)).unwrap(), 3);
        assert_eq!(slot, None);
    }

    #[test]
    fn a_device_that_was_not_opened_is_told_with_the_reason() {
        for (allowed, why) in [
            (false, "access to the device was not allowed"),
            (true, "Android gave no connection to the device"),
        ] {
            let mut slot = None;
            let device = "usb:/dev/bus/usb/001/002";
            let e = AppError::new(Kind::Refused, not_opened_text(device, allowed));
            noted::<()>(&mut slot, device, Err(e.into())).unwrap_err();
            assert_eq!(slot, Some(Failure::other(why, device)));
        }
    }

    #[test]
    fn a_device_is_shown_as_opening_until_its_open_ends() {
        let count = |device: &str| {
            let opening = snapshot().opening;
            opening.iter().filter(|d| *d == device).count()
        };
        let first = Opening::new("usb:test-1");
        let second = Opening::new("usb:test-2");
        assert_eq!((count("usb:test-1"), count("usb:test-2")), (1, 1));
        assert!(status().contains("Opening usb:test-1 ..."));
        drop(first);
        assert_eq!((count("usb:test-1"), count("usb:test-2")), (0, 1));
        drop(second);
        assert_eq!(count("usb:test-2"), 0);
    }

    /// A scratch file of @bytes, removed on drop.
    #[cfg(any(target_os = "android", target_os = "linux"))]
    struct Scratch(std::path::PathBuf);

    #[cfg(any(target_os = "android", target_os = "linux"))]
    impl Scratch {
        fn new(test: &str, bytes: &[u8]) -> Scratch {
            let path = std::env::temp_dir().join(format!("abfs-app-{}-{test}", std::process::id()));
            std::fs::write(&path, bytes).expect("writing a scratch file");
            Scratch(path)
        }
    }

    #[cfg(any(target_os = "android", target_os = "linux"))]
    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Err(e) = std::fs::remove_file(&self.0) {
                eprintln!("removing {}: {e}", self.0.display());
            }
        }
    }

    /// `open_usb` on a regular file of @bytes: its error.
    #[cfg(any(target_os = "android", target_os = "linux"))]
    fn open_usb_file(test: &str, bytes: &[u8]) -> AppError {
        use std::os::fd::AsFd;
        let scratch = Scratch::new(test, bytes);
        let file = std::fs::File::open(&scratch.0).expect("the scratch file");
        open_usb(file.as_fd(), "/dev/bus/usb/001/002").unwrap_err()
    }

    #[cfg(any(target_os = "android", target_os = "linux"))]
    #[test]
    fn open_usb_on_what_is_not_usbfs_fails_with_its_kind() {
        let usb = "usb:/dev/bus/usb/001/002: ";
        // No descriptors at all: no mass-storage interface.
        let e = open_usb_file("empty", &[]);
        assert_eq!(e.kind, Kind::Unsupported, "{e}");
        assert!(e.msg.starts_with(usb), "{e}");
        // A stick's descriptors, its interface as alternate setting 1 only.
        let mut alt = abfs_usb_sim::descriptors();
        alt[18 + 9 + 3] = 1;
        let e = open_usb_file("alt", &alt);
        assert_eq!(e.kind, Kind::Unsupported, "{e}");
        assert!(e.msg.contains("alternate setting 1"), "{e}");
        // A stick's descriptors: found, but a regular file takes no usbfs ioctl.
        let e = open_usb_file("stick", &abfs_usb_sim::descriptors());
        assert_eq!(e.kind, Kind::Refused, "{e}");
        assert!(e.msg.starts_with(usb), "{e}");
        // A directory cannot be read.
        let dir = std::fs::File::open(std::env::temp_dir()).expect("the temporary directory");
        let e = open_usb(std::os::fd::AsFd::as_fd(&dir), "dir").unwrap_err();
        assert_eq!(e.kind, Kind::Io, "{e}");
        assert!(e.msg.starts_with("usb:dir: "), "{e}");
    }

    #[cfg(any(target_os = "android", target_os = "linux"))]
    #[test]
    fn usb_open_errors_have_their_kinds() {
        use abfs_block_source::usb::CodecError;
        use abfs_block_source::usb::descriptors::DescriptorError;
        use abfs_block_source::usb::disk::InitError;
        use abfs_block_source::usb::usbfs::OpenError;
        use bcachefs_kernel::os::block_source::SourceError;

        let opens = [
            (OpenError::Dup(24), Kind::Io),
            (OpenError::Descriptors(5), Kind::Io),
            (
                OpenError::Interface(DescriptorError::Truncated {
                    at: 0,
                    needed: 18,
                    got: 0,
                }),
                Kind::Unsupported,
            ),
            (
                OpenError::AltSetting {
                    interface: 0,
                    alt: 1,
                },
                Kind::Unsupported,
            ),
            (
                OpenError::Disconnect {
                    interface: 0,
                    errno: 25,
                },
                Kind::Refused,
            ),
            (
                OpenError::Claim {
                    interface: 0,
                    errno: 16,
                },
                Kind::Refused,
            ),
        ];
        for (e, kind) in opens {
            assert_eq!(usbfs_kind(&e), kind, "{e}");
        }
        let inits = [
            (
                InitError::Command {
                    command: "INQUIRY",
                    error: SourceError::Gone,
                },
                Kind::Gone,
            ),
            (
                InitError::Command {
                    command: "INQUIRY",
                    error: SourceError::Timeout,
                },
                Kind::Timeout,
            ),
            (
                InitError::Answer {
                    command: "INQUIRY",
                    error: CodecError::Short {
                        what: "INQUIRY data",
                        needed: 36,
                        got: 5,
                    },
                },
                Kind::Unsupported,
            ),
        ];
        for (e, kind) in inits {
            assert_eq!(init_kind(&e), kind, "{e}");
        }
    }

    #[test]
    fn the_report_is_written_whole_or_not_at_all() {
        let dir = std::env::temp_dir().join(format!("abfs-app-{}-report", std::process::id()));
        std::fs::create_dir(&dir).expect("a scratch directory");
        log(Priority::Info, "the line of this test");
        write_report(&dir).expect("written");
        let written = std::fs::read_to_string(dir.join(REPORT)).expect("the report");
        assert!(written.contains("Z I the line of this test\n"), "{written}");
        let files = std::fs::read_dir(&dir).expect("the directory").count();
        assert_eq!(files, 1, "nothing beside it");
        // The next one cannot be written: the old one is gone too.
        std::fs::create_dir(dir.join("report.txt.new")).expect("in the way");
        let e = write_report(&dir).expect_err("no file can be made there");
        assert_eq!(e.kind, Kind::Io, "{e}");
        assert!(!dir.join(REPORT).exists(), "an old report left");
        std::fs::remove_dir_all(&dir).expect("removing the scratch directory");
        let e = write_report(&dir).expect_err("no directory");
        assert_eq!(e.kind, Kind::Io, "{e}");
        assert!(e.msg.starts_with("report.txt: "), "{e}");
    }

    #[test]
    fn a_missing_image_is_not_found() {
        let e = open_image(Path::new("/nonexistent-abfs-dir"), "smoke.img").unwrap_err();
        assert_eq!(e.kind, Kind::NotFound);
        assert!(e.msg.starts_with("image:smoke.img: "), "{e}");
    }
}
