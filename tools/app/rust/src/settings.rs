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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    /// The option "Open unverified files too" ([`crate::api::set_unverified_too`]).
    pub unverified_too: bool,
    pub appearance: ThemePreference,
}

impl Settings {
    const DEFAULT: Settings = Settings {
        unverified_too: false,
        appearance: ThemePreference::System,
    };

    fn text(self) -> String {
        let unverified_too = if self.unverified_too { "on" } else { "off" };
        let appearance = match self.appearance {
            ThemePreference::System => "system",
            ThemePreference::Light => "light",
            ThemePreference::Dark => "dark",
        };
        format!(
            "androidbcachefs settings, version 1\n\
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
        let mut all = [false, true].into_iter().flat_map(|unverified_too| {
            appearances.map(|appearance| Settings {
                unverified_too,
                appearance,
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

/// @settings in the file in @dir, on the storage once this returns.
fn write(dir: &Path, settings: Settings) -> io::Result<()> {
    let new = dir.join(format!("{FILE}.new"));
    let mut file = File::create(&new)?;
    file.write_all(settings.text().as_bytes())?;
    file.sync_all()?;
    fs::rename(&new, dir.join(FILE))?;
    File::open(dir)?.sync_all()
}

/// As [`write`]. If that fails the earlier file is removed: it may have the option on that the user has
/// just switched off.
fn write_or_remove(dir: &Path, settings: Settings) -> Result<(), String> {
    write(dir, settings).map_err(|e| match fs::remove_file(dir.join(FILE)) {
        Err(left) if left.kind() != ErrorKind::NotFound => {
            format!("{FILE}: {e}; the earlier one could not be removed: {left}")
        }
        _ => format!("{FILE}: {e}"),
    })
}

struct State {
    /// The app's files directory, once it is known.
    dir: Option<PathBuf>,
    now: Settings,
    /// The last change is not in the file.
    unsaved: bool,
}

/// The settings and their file.
struct Keeper {
    /// Held only to look at it or to change it, never while a file is read or written.
    state: Mutex<State>,
    /// Held by the one who writes the file.
    writing: Mutex<()>,
}

/// Those of the app.
static KEEPER: Keeper = Keeper::new();

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Keeper {
    const fn new() -> Keeper {
        Keeper {
            state: Mutex::new(State {
                dir: None,
                now: Settings::DEFAULT,
                unsaved: false,
            }),
            writing: Mutex::new(()),
        }
    }

    /// The settings are those kept in @dir from now on; only the first call does anything.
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
            }
        }
    }

    /// Whether @change made them others.
    fn set(&self, change: impl FnOnce(&mut Settings)) -> bool {
        let mut state = locked(&self.state);
        let before = state.now;
        change(&mut state.now);
        state.now != before
    }

    /// Writes them as they are now, so that whoever is the last to write has the newest.
    fn save(&self) {
        let _writing = locked(&self.writing);
        let (dir, now) = {
            let state = locked(&self.state);
            (state.dir.clone(), state.now)
        };
        let saved = dir.map_or_else(
            || Err(format!("{FILE}: the app's files directory is not known")),
            |dir| write_or_remove(&dir, now),
        );
        let before = std::mem::replace(&mut locked(&self.state).unsaved, saved.is_err());
        if let Err(why) = saved
            && !before
        {
            let line = format!("the settings could not be saved: {why}");
            log(Priority::Error, &line);
        }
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
    let changed = KEEPER.set(change);
    if changed {
        let has_dir = locked(&KEEPER.state).dir.is_some();
        let thread = thread::Builder::new().name("abfs-settings".into());
        if !has_dir || thread.spawn(|| KEEPER.save()).is_err() {
            KEEPER.save();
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
        for unverified_too in [true, false] {
            for appearance in [
                ThemePreference::Dark,
                ThemePreference::Light,
                ThemePreference::System,
            ] {
                let settings = Settings {
                    unverified_too,
                    appearance,
                };
                let app = dir.started();
                assert!(app.set(|s| *s = settings), "{settings:?}");
                assert!(!app.set(|s| *s = settings), "the same again");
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
    fn the_file_can_be_read_by_a_person() {
        assert_eq!(
            ON.text(),
            "androidbcachefs settings, version 1\nopen unverified files too: on\nappearance: dark\n"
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
            assert_eq!(is(&dir.started()), (Settings::default(), false));
        }
        fs::remove_file(dir.file()).expect("removed");
        fs::create_dir(dir.file()).expect("a directory in its place");
        assert_eq!(is(&dir.started()).0, Settings::default());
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
        let why = write_or_remove(&dir.0, ON).expect_err("a directory is there");
        assert!(why.contains("could not be removed"), "{why}");
    }
}
