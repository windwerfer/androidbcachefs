// SPDX-License-Identifier: GPL-2.0-only
//! The app's settings (plan-goal6 S6): in memory for whoever asks, and in one small text file in the
//! app's own files directory, so that they outlive the process. That file is trusted only if it is
//! to the letter one that this version writes; anything else gives the defaults, with which no
//! unverified file opens.

use std::fs::{self, File};
use std::io::{self, ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;

use abfs_android_glue::{Priority, log};
use abfs_ui::egui::ThemePreference;

/// The name of the file.
pub const FILE: &str = "settings.txt";
/// The most bytes read of it, more than any text of [`Settings::text`] has.
const READ_MAX: u64 = 1024;

/// How often the user was asked for something that is asked twice at most.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Asked {
    #[default]
    No,
    /// Without an answer so far: the question can close by itself.
    Once,
    /// Answered, or asked twice.
    Done,
}

impl Asked {
    pub(crate) fn once_more(self) -> Asked {
        match self {
            Asked::No => Asked::Once,
            Asked::Once | Asked::Done => Asked::Done,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// The option "Open unverified files too" ([`crate::api::set_unverified_too`]).
    pub unverified_too: bool,
    pub appearance: ThemePreference,
    /// Whether the app may show notifications ([`crate::api::notices_asked`]).
    pub notices_asked: Asked,
}

impl Settings {
    /// What holds unless the file says otherwise.
    pub const DEFAULT: Settings = Settings {
        unverified_too: false,
        appearance: ThemePreference::System,
        notices_asked: Asked::No,
    };

    fn text(self) -> String {
        let unverified_too = if self.unverified_too { "on" } else { "off" };
        let appearance = match self.appearance {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        };
        let notices_asked = match self.notices_asked {
            Asked::No => "no",
            Asked::Once => "once",
            Asked::Done => "yes",
        };
        format!(
            "androidbcachefs settings, version 1\n\
             asked for notifications: {notices_asked}\n\
             open unverified files too: {unverified_too}\n\
             appearance: {appearance}\n"
        )
    }

    /// The settings whose [`Self::text`] is @text.
    fn parse(text: &[u8]) -> Option<Settings> {
        let appearances = [
            ThemePreference::System,
            ThemePreference::Light,
            ThemePreference::Dark,
        ];
        let asked = [Asked::No, Asked::Once, Asked::Done];
        let switches = asked
            .into_iter()
            .flat_map(|asked| [(asked, false), (asked, true)]);
        let mut all = switches.flat_map(|(notices_asked, unverified_too)| {
            appearances.map(|appearance| Settings {
                unverified_too,
                appearance,
                notices_asked,
            })
        });
        all.find(|settings| settings.text().as_bytes() == text)
    }
}

/// The settings kept in @dir, the defaults if there are none.
fn read(dir: &Path) -> io::Result<Settings> {
    let file = match File::open(dir.join(FILE)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Settings::DEFAULT),
        opened => opened?,
    };
    let mut text = Vec::new();
    file.take(READ_MAX).read_to_end(&mut text)?;
    Settings::parse(&text)
        .ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "not as this version writes it"))
}

/// @settings beside the file in @dir, on the storage once this returns.
fn write_new(dir: &Path, settings: Settings) -> io::Result<()> {
    let mut file = File::create(new_file(dir))?;
    file.write_all(settings.text().as_bytes())?;
    file.sync_all()
}

fn new_file(dir: &Path) -> PathBuf {
    dir.join(format!("{FILE}.new"))
}

/// What was renamed or removed in @dir is so on the storage too.
fn sync(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

struct State {
    /// The app's files directory, once it is known.
    dir: Option<PathBuf>,
    now: Settings,
    /// The last change is not in the file.
    unsaved: bool,
}

/// The settings and their file. Who holds several of these locks took them in this order.
struct Keeper {
    /// Held by the one who writes, until that is on the storage.
    writing: Mutex<()>,
    /// Held only to put the new file in its place or to remove the one there.
    placing: Mutex<()>,
    /// Held only to look at it or to change it.
    state: Mutex<State>,
}

/// Those of the app.
static KEEPER: Keeper = Keeper::new();

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keeper {
    const fn new() -> Keeper {
        Keeper {
            writing: Mutex::new(()),
            placing: Mutex::new(()),
            state: Mutex::new(State {
                dir: None,
                now: Settings::DEFAULT,
                unsaved: false,
            }),
        }
    }

    /// The settings are those kept in @dir from now on; only the first call does anything. A file that is
    /// not used is removed: a later start must not find the option on in it after all.
    fn start(&self, dir: &Path) {
        let read = read(dir);
        {
            let mut state = locked(&self.state);
            if state.dir.is_some() {
                return;
            }
            state.dir = Some(dir.to_path_buf());
            state.now = *read.as_ref().unwrap_or(&Settings::DEFAULT);
        }
        match read {
            Ok(settings) if settings.unverified_too => {
                log(Priority::Info, "unverified files open too, as set earlier");
            }
            Ok(_) => {}
            Err(e) => {
                let line = format!("{FILE} is not used, the settings are the defaults: {e}");
                log(Priority::Warn, &line);
                if let Err(e) = self.remove(dir) {
                    self.failed(&format!("{FILE} could not be removed: {e}"));
                }
            }
        }
    }

    /// Whether @change made them others, and whether they are to be saved: also if an earlier change was not.
    fn set(&self, change: impl FnOnce(&mut Settings)) -> (bool, bool) {
        let mut state = locked(&self.state);
        let before = state.now;
        change(&mut state.now);
        let changed = state.now != before;
        (changed, changed || state.unsaved)
    }

    fn dir_and_now(&self) -> (Option<PathBuf>, Settings) {
        let state = locked(&self.state);
        (state.dir.clone(), state.now)
    }

    /// The last change is not in the file, and @why; logged once.
    fn failed(&self, why: &str) {
        if !std::mem::replace(&mut locked(&self.state).unsaved, true) {
            let line = format!("the settings could not be saved: {why}");
            log(Priority::Error, &line);
        }
    }

    fn remove(&self, dir: &Path) -> io::Result<()> {
        {
            let _placing = locked(&self.placing);
            match fs::remove_file(dir.join(FILE)) {
                Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
                removed => removed?,
            }
        }
        sync(dir)
    }

    /// Removes the file unless the option is off in it: whether it did.
    fn take_back(&self, dir: &Path) -> io::Result<bool> {
        let _placing = locked(&self.placing);
        if read(dir).is_ok_and(|kept| !kept.unverified_too) {
            return Ok(false);
        }
        fs::remove_file(dir.join(FILE)).map(|()| true)
    }

    /// Puts the new file, which has @settings, in its place, unless they are others by now: whoever changed
    /// them writes them too.
    fn place(&self, dir: &Path, settings: Settings) -> io::Result<bool> {
        {
            let _placing = locked(&self.placing);
            if locked(&self.state).now != settings {
                return Ok(false);
            }
            fs::rename(new_file(dir), dir.join(FILE))?;
        }
        sync(dir).map(|()| true)
    }

    /// Writes them as they are now. If the option is off, a file that has it on goes first, without waiting
    /// for another writer: the process may end at any moment. If the write fails, the earlier file goes too.
    fn save(&self) {
        let (Some(dir), now) = self.dir_and_now() else {
            return self.failed("the app's files directory is not known");
        };
        if !now.unverified_too
            && let Err(e) = self
                .take_back(&dir)
                .and_then(|gone| if gone { sync(&dir) } else { Ok(()) })
        {
            // The write below may still replace it, and says so if not.
            let line = format!("{FILE}, with the option on, could not be removed: {e}");
            log(Priority::Warn, &line);
        }
        let _writing = locked(&self.writing);
        // Maybe newer: the last to write has the newest.
        let (_, now) = self.dir_and_now();
        match write_new(&dir, now).and_then(|()| self.place(&dir, now)) {
            Ok(true) => {
                let mut state = locked(&self.state);
                // A newer change may have found nobody to write it.
                if state.now == now {
                    state.unsaved = false;
                }
            }
            Ok(false) => {}
            Err(e) => {
                let left = self.remove(&dir).err();
                let left =
                    left.map(|left| format!("; the earlier one could not be removed: {left}"));
                self.failed(&format!("{FILE}: {e}{}", left.unwrap_or_default()));
            }
        }
    }

    /// In place of [`Self::save`] on a thread that must not wait for the storage: nothing is written, but no
    /// file stays that has the option on once it is off.
    fn do_not_save(&self, why: &str) {
        let (dir, now) = self.dir_and_now();
        let left = dir.filter(|_| !now.unverified_too);
        let left = left.and_then(|dir| self.take_back(&dir).err());
        let left = left.map(|left| format!("; {FILE} could not be removed: {left}"));
        self.failed(&format!("{why}{}", left.unwrap_or_default()));
    }
}

/// Reads the settings kept in @dir, the app's files directory; before the first file is opened.
pub fn start(dir: &Path) {
    KEEPER.start(dir);
}

/// The settings, and whether their last change could not be saved.
pub fn now() -> (Settings, bool) {
    let state = locked(&KEEPER.state);
    (state.now, state.unsaved)
}

/// Whether @change made the settings others. They hold at once; a thread of their own writes them, as the
/// one that draws must not wait for the storage.
pub fn change(change: impl FnOnce(&mut Settings)) -> bool {
    let (changed, to_save) = KEEPER.set(change);
    if to_save {
        let thread = thread::Builder::new().name("abfs-settings".into());
        if locked(&KEEPER.state).dir.is_none() {
            KEEPER.do_not_save("the app's files directory is not known");
        } else if let Err(e) = thread.spawn(|| KEEPER.save()) {
            KEEPER.do_not_save(&format!("no thread to write them: {e}"));
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Settings = Settings {
        unverified_too: true,
        appearance: ThemePreference::Dark,
        notices_asked: Asked::Done,
    };

    /// A directory of its own, removed on drop.
    struct Dir(PathBuf);

    impl Dir {
        fn new(test: &str) -> Dir {
            let name = format!("abfs-settings-{}-{test}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            fs::create_dir(&dir).expect("a scratch directory");
            Dir(dir)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }

        /// What an app that starts now has.
        fn started(&self) -> Keeper {
            let keeper = Keeper::new();
            keeper.start(&self.0);
            keeper
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            if let Err(e) = fs::remove_dir_all(&self.0) {
                eprintln!("removing {}: {e}", self.0.display());
            }
        }
    }

    fn is(keeper: &Keeper) -> (Settings, bool) {
        let state = locked(&keeper.state);
        (state.now, state.unsaved)
    }

    #[test]
    fn what_was_set_is_there_after_a_restart() {
        let dir = Dir::new("restart");
        assert_eq!(is(&dir.started()), (Settings::default(), false), "no file");
        for (unverified_too, notices_asked) in [
            (true, Asked::No),
            (false, Asked::Once),
            (false, Asked::Done),
        ] {
            for appearance in [
                ThemePreference::Dark,
                ThemePreference::Light,
                ThemePreference::System,
            ] {
                let settings = Settings {
                    unverified_too,
                    appearance,
                    notices_asked,
                };
                let app = dir.started();
                assert_eq!(app.set(|s| *s = settings), (true, true), "{settings:?}");
                assert_eq!(app.set(|s| *s = settings), (false, false), "the same");
                app.save();
                assert_eq!(is(&app), (settings, false));
                assert_eq!(is(&dir.started()), (settings, false));
                let files = fs::read_dir(&dir.0).expect("the directory").count();
                assert_eq!(files, 1, "nothing beside it");
            }
        }
        // A second directory changes nothing.
        let app = dir.started();
        app.set(|s| *s = ON);
        app.start(&dir.0);
        assert_eq!(is(&app).0, ON);
    }

    #[test]
    fn a_question_without_an_answer_comes_twice_at_most() {
        let once = Asked::default().once_more();
        assert_eq!(once, Asked::Once);
        assert_eq!(once.once_more(), Asked::Done);
        assert_eq!(Asked::Done.once_more(), Asked::Done);
    }

    #[test]
    fn the_file_can_be_read_by_a_person() {
        assert_eq!(
            ON.text(),
            "androidbcachefs settings, version 1\nasked for notifications: yes\nopen unverified files too: on\n\
             appearance: dark\n"
        );
        assert_eq!(Settings::DEFAULT, Settings::default());
        assert!((ON.text().len() as u64) < READ_MAX / 2);
    }

    #[test]
    fn a_file_with_any_doubt_gives_the_defaults() {
        let dir = Dir::new("doubt");
        let good = ON.text();
        let mut bad: Vec<Vec<u8>> = (0..good.len())
            .map(|end| good.as_bytes()[..end].to_vec())
            .collect();
        // Each bit of it the other way round.
        for bit in 0..good.len() * 8 {
            let mut one = good.clone().into_bytes();
            one[bit / 8] ^= 1 << (bit % 8);
            bad.push(one);
        }
        bad.extend([
            format!("{good}\n").into_bytes(),
            format!("{good}more: on\n").into_bytes(),
            good.replace("version 1", "version 2").into_bytes(),
            good.replace(": on", ": ON").into_bytes(),
            good.replace('\n', "\r\n").into_bytes(),
            [good.as_bytes(), &[0; 4096]].concat(),
            vec![0xff; 1 << 20],
        ]);
        for text in bad {
            // One that is another good file cannot have the option on by a doubt.
            assert_eq!(Settings::parse(&text), None, "{} bytes", text.len());
        }
        for text in ["", "open unverified files too: on\n", &"x".repeat(1 << 20)] {
            fs::write(dir.file(), text).expect("written");
            let app = dir.started();
            assert_eq!(is(&app), (Settings::default(), false));
            assert!(!dir.file().exists(), "a later start must not find it");
            // Off is what it is already: nothing is left that could say otherwise.
            assert_eq!(app.set(|s| s.unverified_too = false), (false, false));
        }
        fs::create_dir(dir.file()).expect("a directory in its place");
        let app = dir.started();
        assert_eq!(is(&app), (Settings::default(), true), "not removed: told");
        fs::remove_dir(dir.file()).expect("out of the way");
        assert_eq!(app.set(|s| s.unverified_too = false), (false, true));
        app.save();
        assert_eq!(is(&app), (Settings::default(), false));
        assert_eq!(read(&dir.0).expect("written"), Settings::default());
    }

    #[test]
    fn switched_off_the_option_is_gone_before_anything_is_written() {
        let dir = Dir::new("off");
        let app = dir.started();
        assert!(!app.take_back(&dir.0).expect("no file is no failure"));
        app.set(|s| *s = ON);
        app.save();
        app.set(|s| s.unverified_too = false);
        assert!(app.take_back(&dir.0).expect("removed"));
        assert!(!dir.file().exists());
        // One that has it off stays until the next takes its place.
        app.save();
        assert!(!app.take_back(&dir.0).expect("nothing to do"));
        assert!(dir.file().exists());
    }

    #[test]
    fn who_wrote_on_does_not_put_it_in_place_once_it_is_off() {
        let dir = Dir::new("in-flight");
        let app = dir.started();
        app.set(|s| *s = ON);
        write_new(&dir.0, ON).expect("written");
        app.set(|s| s.unverified_too = false);
        assert!(!app.place(&dir.0, ON).expect("no failure"));
        assert!(!dir.file().exists());
        // The process ends here: what is left beside the file counts for nothing.
        assert!(new_file(&dir.0).exists());
        assert_eq!(is(&dir.started()), (Settings::default(), false));
        app.save();
        assert!(!is(&dir.started()).0.unverified_too);
        assert!(!new_file(&dir.0).exists());
    }

    #[test]
    fn without_a_thread_nothing_is_written_and_no_option_stays_on() {
        let dir = Dir::new("no-thread");
        let app = dir.started();
        app.set(|s| *s = ON);
        app.do_not_save("no thread");
        assert_eq!(is(&app), (ON, true));
        assert!(!dir.file().exists());
        app.save();
        app.set(|s| s.unverified_too = false);
        app.do_not_save("no thread");
        assert!(is(&app).1);
        assert!(!dir.file().exists());
        // The same again is saved this time.
        assert_eq!(app.set(|s| s.unverified_too = false), (false, true));
    }

    #[test]
    fn a_failed_write_is_told_and_leaves_no_earlier_option() {
        let dir = Dir::new("failed");
        let app = dir.started();
        app.set(|s| *s = ON);
        app.save();
        // In the way of the new file.
        let new = dir.0.join(format!("{FILE}.new"));
        fs::create_dir(&new).expect("in the way");
        app.set(|s| s.unverified_too = false);
        app.save();
        assert!(is(&app).1, "told");
        assert_eq!(is(&dir.started()).0, Settings::default(), "off, not on");
        // It holds until the app ends, and is saved once that can be done.
        app.set(|s| *s = ON);
        app.save();
        assert_eq!(is(&app), (ON, true));
        assert_eq!(is(&dir.started()).0, Settings::default());
        fs::remove_dir(&new).expect("out of the way");
        app.save();
        assert_eq!(is(&app), (ON, false));
        assert_eq!(is(&dir.started()).0, ON);
    }

    #[test]
    fn without_a_place_for_the_file_a_change_is_told_as_unsaved() {
        let app = Keeper::new();
        app.save();
        assert!(is(&app).1);
        let dir = Dir::new("gone");
        let app = dir.started();
        fs::remove_dir(&dir.0).expect("removed");
        app.set(|s| *s = ON);
        app.save();
        assert_eq!(is(&app), (ON, true));
        fs::create_dir(&dir.0).expect("for the drop");
        // Neither the new file nor the removal of the earlier one.
        fs::create_dir(dir.file()).expect("in its place");
        app.save();
        assert_eq!(is(&app), (ON, true));
    }
}
