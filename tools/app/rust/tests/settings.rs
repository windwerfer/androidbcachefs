// SPDX-License-Identifier: GPL-2.0-only
//! The app's settings from one start to the next (plan-goal6 S6), through its own calls. One test: the
//! settings are those of the process.

use std::path::Path;
use std::time::{Duration, Instant};

use abfs_app::api;
use abfs_app::settings::{self, Asked, FILE, Settings};
use abfs_ui::egui::ThemePreference;

/// Waits until the file in @dir ends with @text: another thread writes it.
fn wait_for(dir: &Path, text: &str) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let now = std::fs::read_to_string(dir.join(FILE)).unwrap_or_else(|e| e.to_string());
        if now.ends_with(text) {
            return;
        }
        assert!(Instant::now() < end, "not {text:?} but {now:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn the_kept_settings_hold_before_the_first_open_and_a_change_is_kept() {
    let dir = std::env::temp_dir().join(format!("abfs-app-{}-settings", std::process::id()));
    std::fs::create_dir(&dir).expect("a scratch directory");
    let kept = "androidbcachefs settings, version 1\nasked for notifications: no\n\
        open unverified files too: on\nappearance: dark\n";
    std::fs::write(dir.join(FILE), kept).expect("written");

    assert_eq!(api::snapshot().settings, Settings::default());
    api::start(&dir);
    let snapshot = api::snapshot();
    let settings = Settings {
        unverified_too: true,
        appearance: ThemePreference::Dark,
        notices_asked: Asked::No,
    };
    assert_eq!((snapshot.settings, snapshot.unsaved), (settings, false));

    api::set_unverified_too(false);
    assert!(!api::snapshot().settings.unverified_too, "at once");
    wait_for(&dir, "too: off\nappearance: dark\n");
    api::set_appearance(ThemePreference::Light);
    wait_for(&dir, "too: off\nappearance: light\n");
    api::notices_asked();
    let asked = "\nopen unverified files too: off\nappearance: light\n";
    wait_for(&dir, &format!("notifications: once{asked}"));
    api::notices_answered();
    wait_for(&dir, &format!("notifications: yes{asked}"));
    // An answer to the first question is one too: there is no second.
    settings::change(|settings| settings.notices_asked = Asked::No);
    wait_for(&dir, &format!("notifications: no{asked}"));
    api::notices_answered();
    wait_for(&dir, &format!("notifications: yes{asked}"));
    // Many in a row: the last one stays.
    for n in 0..=20 {
        api::set_unverified_too(n % 2 == 0);
    }
    wait_for(&dir, "too: on\nappearance: light\n");
    assert!(!api::snapshot().unsaved);
    // A thread that writes the same once more may still be in it.
    let end = Instant::now() + Duration::from_secs(60);
    while let Err(e) = std::fs::remove_dir_all(&dir) {
        assert!(Instant::now() < end, "removing {}: {e}", dir.display());
        std::thread::sleep(Duration::from_millis(5));
    }
}
