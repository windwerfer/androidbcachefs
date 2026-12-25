// SPDX-License-Identifier: GPL-2.0-only
//! The screens drawn and pressed without a graphics chip (tools/ui-sim), at the sizes of a small
//! phone, a phone and a tablet, with the usual and with large text.

use abfs_ui::egui::accesskit::Role;
use abfs_ui::egui::{
    Context, Event, Key, MissingGlyphPolicy, Modifiers, Pos2, RawInput, Theme, ThemePreference,
    Vec2, vec2,
};
use abfs_ui::{Action, Disk, Form, PAGE, Screens, Shown, Warning, look, texts};
use abfs_ui_sim::{Control, Device, Frame, finger, samples};

const FONT: &[u8] = epaint_default_fonts::UBUNTU_LIGHT;
const SMALL: Vec2 = vec2(320.0, 480.0);
const PHONE: Vec2 = vec2(360.0, 740.0);
const TABLET: Vec2 = vec2(1280.0, 800.0);
/// So high that nothing has to be scrolled to.
const HIGH: f32 = 60_000.0;

/// Screens on a device, with what they show.
struct Test {
    device: Device,
    screens: Screens,
    shown: Shown,
}

impl Test {
    fn new(size: Vec2, theme: Theme, shown: Shown) -> Test {
        Test {
            device: Device::new(FONT, size, 2.0, theme),
            screens: Screens::default(),
            shown,
        }
    }

    fn settle(&mut self) -> Frame {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.settle(&mut draw)
    }

    /// Scrolls until @name is on the screen; where it is then.
    fn scroll_to(&mut self, name: &str) -> Pos2 {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.scroll_to(name, &mut draw)
    }

    fn frame(&mut self, events: Vec<Event>) -> Frame {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.frame(events, &mut draw)
    }

    /// Frames for @seconds.
    fn wait(&mut self, seconds: f64) -> Frame {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.wait(seconds, &mut draw)
    }

    fn press(&mut self, name: &str) -> Vec<Action> {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.press(name, &mut draw)
    }

    fn scroll(&mut self, by: f32) -> Frame {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.scroll(by, &mut draw)
    }

    /// The button to the report pressed, and @text shown as the app does it.
    fn read(&mut self, form: Form, text: &str) {
        assert_eq!(self.press(texts::READ), [Action::Read(form)]);
        self.screens.read(form, text.into());
    }
}

/// The lines of the report on the screen, without the empty ones.
fn lines_of(frame: &Frame) -> Vec<&str> {
    let texts = frame.texts.iter().map(|t| t.text.as_str());
    let other = [texts::REPORT, texts::SHARE, texts::ABOUT_FULL];
    texts.filter(|text| !other.contains(text)).collect()
}

/// @test for each size, look and size of text, all at the same time: a frame takes long in a debug
/// build.
fn on_every_device(shown: &Shown, high: bool, test: impl Fn(Test, &str) + Sync) {
    let test = &test;
    std::thread::scope(|scope| {
        for size in [SMALL, PHONE, TABLET] {
            for (theme, text_scale) in
                [(Theme::Light, 1.0), (Theme::Dark, 1.3), (Theme::Light, 2.0)]
            {
                let size = if high { vec2(size.x, HIGH) } else { size };
                let shown = Shown {
                    text_scale,
                    ..shown.clone()
                };
                scope.spawn(move || {
                    let at = format!("{size:?}, {theme:?}, text {text_scale}");
                    test(Test::new(size, theme, shown), &at);
                });
            }
        }
    });
}

/// Fails if a text is cut off at a side, left out in part, or painted over another.
fn check_layout(frame: &Frame, width: f32, at: &str) {
    /// What rounding may add, in points.
    const ROUNDING: f32 = 1.0;
    for (i, one) in frame.texts.iter().enumerate() {
        assert!(!one.elided, "{at}: an end is missing: {one:?}");
        let (left, right) = (one.clip.left().max(0.0), one.clip.right().min(width));
        assert!(
            one.rect.left() >= left - ROUNDING && one.rect.right() <= right + ROUNDING,
            "{at}: cut off: {one:?}"
        );
        for other in &frame.texts[i + 1..] {
            let both = one.rect.intersect(other.rect).shrink(ROUNDING);
            assert!(!both.is_positive(), "{at}: {one:?} is over {other:?}");
        }
    }
    for control in &frame.controls {
        let rect = control.rect;
        assert!(
            rect.left() >= -ROUNDING && rect.right() <= width + ROUNDING,
            "{at}: {control:?}"
        );
        assert!(rect.height() >= 47.0, "{at}: too small: {control:?}");
        assert!(!control.name.is_empty(), "{at}: no name: {control:?}");
    }
}

/// Whether the part that scrolls begins with @text, whole.
fn begins_with(frame: &Frame, text: &str) -> bool {
    frame.texts.iter().any(|one| {
        let below = one.rect.top() - one.clip.top();
        one.text == text && (0.0..30.0).contains(&below)
    })
}

/// Every text of @shown that the first screen has to have.
fn texts_of(shown: &Shown) -> Vec<String> {
    let mut texts: Vec<String> = shown.stopped.iter().cloned().collect();
    let failure = shown.failure.iter();
    texts.extend(failure.flat_map(|f| [f.why.clone(), f.device.clone()]));
    texts.extend(shown.opening.iter().map(|d| texts::opening(d)));
    texts.extend(shown.idle.then(|| texts::NO_DISK.to_string()));
    texts.extend(shown.unsaved.then(|| texts::NOT_SAVED.to_string()));
    for disk in &shown.disks {
        texts.extend([disk.name.clone(), disk.place.clone(), disk.access.clone()]);
        texts.extend(disk.lines.iter().map(|line| line.text.clone()));
        texts.extend(disk.counts.iter().cloned());
        let on = disk.rescue.as_ref().and_then(|rescue| rescue.on);
        texts.extend(on.map(|all| texts::rescue_is_on(&disk.name, all)));
    }
    texts
}

fn names(frame: &Frame) -> Vec<&str> {
    frame.controls.iter().map(|c| c.name.as_str()).collect()
}

fn state(name: &str) -> Shown {
    let mut states = samples::states().into_iter();
    let state = states.find(|(is, _)| *is == name);
    state.unwrap_or_else(|| panic!("no state {name}")).1
}

#[test]
fn every_state_is_drawn_whole_on_every_device() {
    for (name, shown) in samples::states() {
        on_every_device(&shown, true, |mut test, at| {
            test.device
                .ctx
                .set_missing_glyph_policy(MissingGlyphPolicy::Panic);
            let frame = test.settle();
            let at = format!("{name}, {at}");
            check_layout(&frame, test.device.ctx.content_rect().width(), &at);
            for text in texts_of(&shown) {
                assert!(
                    frame.has_text(&text),
                    "{at}: not {text:?} in {}",
                    frame.text()
                );
            }
            let files = shown.disks.iter().filter(|d| d.root.is_some()).count();
            let lists = shown.disks.iter().filter(|d| d.list.is_some()).count();
            let count = |of: &str| names(&frame).iter().filter(|name| **name == of).count();
            assert_eq!(count(texts::OPEN_FILES), files, "{at}");
            assert_eq!(count(texts::SHOW_LIST), lists, "{at}");
            assert_eq!(count(texts::SETTINGS), 1, "{at}");
            let rescues = shown.disks.iter().filter_map(|d| d.rescue.as_ref());
            let on = rescues.clone().filter(|rescue| rescue.on.is_some()).count();
            let off = rescues.count() - on;
            assert_eq!(count(texts::RESCUE), off, "{at}");
            for of_one in [texts::ALL_FILES, texts::SHOW_RESCUED, texts::END_RESCUE] {
                assert_eq!(count(of_one), on, "{at}: {of_one}");
            }
            let all = files + lists + off + 3 * on + 1;
            assert_eq!(frame.controls.len(), all, "{at}");
        });
    }
}

#[test]
fn many_disks_and_names_made_to_break_a_layout_are_drawn_whole() {
    let shown = samples::many();
    on_every_device(&shown, true, |mut test, at| {
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        for text in texts_of(&shown).iter().filter(|text| !text.is_empty()) {
            assert!(frame.has_text(text), "{at}: not {text:?}");
        }
    });
}

#[test]
fn the_last_of_many_disks_can_be_scrolled_to_and_opened() {
    let mut shown = samples::many();
    for disk in &mut shown.disks {
        (disk.root, disk.list) = (None, None);
    }
    let last = shown.disks.last_mut().expect("a disk");
    last.root = Some("the last".into());
    for size in [SMALL, TABLET] {
        let mut test = Test::new(size, Theme::Light, shown.clone());
        let asked = test.press(texts::OPEN_FILES);
        assert_eq!(asked, [Action::OpenFiles("the last".into())], "{size:?}");
    }
}

#[test]
fn the_button_of_a_disk_asks_for_its_files_once() {
    on_every_device(&state("open"), false, |mut test, at| {
        let root = test.shown.disks[0].root.clone().expect("an open disk");
        let asked = test.press(texts::OPEN_FILES);
        assert_eq!(asked, [Action::OpenFiles(root)], "{at}");
        test.settle();
    });
}

#[test]
fn the_gear_opens_the_settings_and_the_arrow_closes_them() {
    on_every_device(&state("damage-found"), false, |mut test, at| {
        assert_eq!(test.press(texts::SETTINGS), [], "{at}");
        let frame = test.settle();
        assert!(frame.control(texts::UNVERIFIED_TOO).is_some(), "{at}");
        assert!(frame.control(texts::OPEN_FILES).is_none(), "{at}");
        assert_eq!(test.press(texts::BACK), [], "{at}");
        assert!(test.settle().control(texts::OPEN_FILES).is_some(), "{at}");
    });
}

#[test]
fn the_apps_name_is_on_one_line_and_as_large_as_there_is_room() {
    /// The size of a title at the usual size of text, in points.
    const TITLE: f32 = 21.0;
    on_every_device(&state("open"), false, |mut test, at| {
        let frame = test.settle();
        let width = test.device.ctx.content_rect().width();
        check_layout(&frame, width, at);
        let name = frame.texts.iter().find(|t| t.text == texts::APP);
        let height = name.expect("the app's name").rect.height();
        let title = TITLE * test.shown.text_scale;
        assert!(height < 1.5 * title, "{at}: on more than one line");
        let least = if width < TABLET.x { 0.5 * title } else { title };
        assert!(height >= least, "{at}: too small: {height}");
    });
}

#[test]
fn back_closes_what_is_over_the_first_screen_and_no_more() {
    let mut test = Test::new(PHONE, Theme::Light, state("open"));
    let first = names(&test.settle()).join(", ");
    assert!(!test.screens.back(), "nothing to go back from");
    test.press(texts::SETTINGS);
    test.screens.warn(Warning::Unverified);
    assert!(test.settle().has_text(texts::WARNING));
    assert!(test.screens.back(), "the warning");
    assert!(test.settle().has_text(texts::APPEARANCE), "behind it");
    assert!(test.screens.back(), "the settings");
    let frame = test.settle();
    assert!(names(&frame).contains(&texts::ABOUT_REFUSED));
    test.screens.disk_opened();
    assert_eq!(names(&test.settle()).join(", "), first);
    assert!(!test.screens.back());
}

#[test]
fn the_settings_are_drawn_whole_on_every_device() {
    on_every_device(&state("no-disk"), true, |mut test, at| {
        test.device
            .ctx
            .set_missing_glyph_policy(MissingGlyphPolicy::Panic);
        for (form, warning) in [
            (texts::REPORT_DEFAULT, texts::ABOUT_DEFAULT),
            (texts::REPORT_FULL, texts::ABOUT_FULL),
        ] {
            if form == texts::REPORT_DEFAULT {
                test.press(texts::SETTINGS);
            } else {
                test.press(form);
            }
            let frame = test.settle();
            check_layout(&frame, test.device.ctx.content_rect().width(), at);
            for text in [
                texts::ABOUT_UNVERIFIED_TOO,
                texts::ABOUT_REPORT,
                warning,
                texts::ONLY_READS,
                texts::LICENCE,
            ] {
                assert!(frame.has_text(text), "{at}: not {text:?}");
            }
            for text in test.shown.versions.iter().map(String::as_str) {
                assert!(frame.has_text(text), "{at}: not {text:?}");
            }
            for text in texts::LICENCES {
                assert!(frame.has_text(text), "{at}: not {text:?}");
            }
        }
    });
}

#[test]
fn every_setting_is_asked_for_once_and_shown_as_the_app_has_it() {
    on_every_device(&state("no-disk"), false, |mut test, at| {
        test.press(texts::SETTINGS);
        for on in [true, false] {
            let asked = test.press(texts::UNVERIFIED_TOO);
            assert_eq!(asked, [Action::SetUnverifiedToo(on)], "{at}");
            let switch = |frame: Frame| frame.control(texts::UNVERIFIED_TOO).and_then(|c| c.on);
            assert_eq!(
                switch(test.settle()),
                Some(!on),
                "{at}: not before the app did it"
            );
            test.shown.unverified_too = on;
            assert_eq!(switch(test.settle()), Some(on), "{at}");
        }
        for (name, to) in [
            (texts::DARK, ThemePreference::Dark),
            (texts::LIGHT, ThemePreference::Light),
            (texts::AS_THE_SYSTEM, ThemePreference::System),
        ] {
            assert_eq!(test.press(name), [Action::SetAppearance(to)], "{at}");
            test.shown.appearance = to;
            assert_eq!(test.press(name), [], "{at}: it is so already");
        }
    });
}

#[test]
fn the_appearance_is_the_systems_unless_one_is_set() {
    for system in [Theme::Light, Theme::Dark] {
        let mut test = Test::new(PHONE, system, state("open"));
        for (appearance, is) in [
            (ThemePreference::System, system),
            (ThemePreference::Light, Theme::Light),
            (ThemePreference::Dark, Theme::Dark),
        ] {
            test.shown.appearance = appearance;
            test.settle();
            assert_eq!(test.device.ctx.theme(), is, "{system:?}, {appearance:?}");
        }
    }
}

#[test]
fn the_report_is_shared_without_the_engines_messages_unless_asked_for() {
    on_every_device(&state("no-disk"), false, |mut test, at| {
        test.press(texts::SETTINGS);
        assert_eq!(
            test.press(texts::SHARE),
            [Action::Share(Form::Default)],
            "{at}"
        );
        assert_eq!(test.press(texts::REPORT_FULL), [], "{at}");
        assert_eq!(
            test.press(texts::SHARE),
            [Action::Share(Form::Full)],
            "{at}"
        );
        assert_eq!(test.press(texts::REPORT_DEFAULT), [], "{at}");
        assert_eq!(
            test.press(texts::SHARE),
            [Action::Share(Form::Default)],
            "{at}"
        );
    });
}

#[test]
fn the_report_is_read_as_it_is_shared() {
    let text = samples::report(8 << 10);
    let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
    on_every_device(&state("damage-found"), true, |mut test, at| {
        test.press(texts::SETTINGS);
        for form in [Form::Default, Form::Full] {
            if form == Form::Full {
                test.press(texts::REPORT_FULL);
            }
            test.read(form, &text);
            let frame = test.settle();
            check_layout(&frame, test.device.ctx.content_rect().width(), at);
            assert_eq!(lines_of(&frame), lines, "{at}");
            assert_eq!(names(&frame), [texts::BACK, texts::SHARE], "{at}");
            let top = |text: &str| {
                let one = frame.texts.iter().find(|t| t.text == text);
                one.map(|t| t.rect.top())
            };
            let warning = top(texts::ABOUT_FULL);
            assert_eq!(warning.is_some(), form == Form::Full, "{at}");
            assert!(
                warning.is_none_or(|top_of| Some(top_of) < top(lines[0])),
                "{at}"
            );
            let shared = [Action::ShareText(text.as_str().into())];
            assert_eq!(test.press(texts::SHARE), shared, "{at}");
            assert_eq!(test.press(texts::BACK), [], "{at}");
        }
    });
}

#[test]
fn the_longest_report_draws_only_what_is_on_the_screen() {
    /// The size of the letters, in points: no line is lower.
    const LETTERS: f32 = 13.0;
    let text = samples::report(96 << 10);
    assert!(text.lines().count() > 2000);
    let last = text.lines().next_back().expect("a line");
    on_every_device(&state("no-disk"), false, |mut test, at| {
        test.press(texts::SETTINGS);
        test.read(Form::Default, &text);
        let height = test.device.ctx.content_rect().height();
        // With one cut off at each end, the title and the button.
        let most = (height / (LETTERS * test.shown.text_scale)) as usize + 4;
        let few = |frame: &Frame| {
            let painted = frame.texts.len();
            assert!(painted > 2 && painted <= most, "{at}: {painted} of {most}");
        };
        test.frame(Vec::new());
        for _ in 0..30 {
            few(&test.frame(Vec::new()));
        }
        assert!(begins_with(&test.settle(), "androidbcachefs: report"));
        let middle = test.scroll(-20_000.0);
        few(&middle);
        assert!(!middle.has_text(last), "{at}");
        let end = test.scroll(-1_000_000.0);
        few(&end);
        assert!(end.has_text(last), "{at}: {}", end.text());
    });
}

#[test]
fn back_from_the_report_leads_to_where_it_was_opened() {
    let text = samples::report(8 << 10);
    let mut test = Test::new(SMALL, Theme::Light, state("no-disk"));
    test.shown.text_scale = 2.0;
    test.press(texts::SETTINGS);
    test.press(texts::REPORT_FULL);
    let place = test.scroll_to(texts::READ);
    for by_arrow in [true, false] {
        test.read(Form::Full, &text);
        let frame = test.settle();
        assert!(begins_with(&frame, texts::ABOUT_FULL), "{}", frame.text());
        let frame = test.scroll(-1000.0);
        assert!(!begins_with(&frame, texts::ABOUT_FULL), "it scrolled");
        // A warning comes over it and goes.
        test.screens.resumed();
        test.screens.warn(Warning::Unverified);
        assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        assert_eq!(lines_of(&test.settle()), lines_of(&frame));
        if by_arrow {
            assert_eq!(test.press(texts::BACK), []);
        } else {
            assert!(test.screens.back());
        }
        let read = test.settle().control(texts::READ).map(|c| c.rect.center());
        assert_eq!(read, Some(place), "the settings, where they were");
    }
    assert!(test.screens.back(), "the settings");
    assert!(!test.screens.back());
}

#[test]
fn the_warning_has_the_approved_words_and_two_buttons() {
    const APPROVED: &str = "This file could not be fully verified. Part of the disk's index is damaged, so \
        bcachefs can't confirm that this file is right. It is probably fine, but it may be wrong or out of \
        date. Many file systems, NTFS for example, don't check file contents and would usually open it \
        without telling you.";
    assert_eq!(
        format!("{} {}", texts::WARNING, texts::WARNING_IS),
        APPROVED
    );
    on_every_device(&state("damage-found"), true, |mut test, at| {
        test.device
            .ctx
            .set_missing_glyph_policy(MissingGlyphPolicy::Panic);
        test.screens.warn(Warning::Unverified);
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        assert!(
            frame.has_text(texts::WARNING) && frame.has_text(texts::WARNING_IS),
            "{at}"
        );
        assert_eq!(names(&frame), ["Open such files anyway", "Cancel"], "{at}");
    });
}

#[test]
fn the_warning_is_answered_once_and_gives_the_screen_back() {
    for (button, answer) in [
        (texts::OPEN_ANYWAY, Action::SetUnverifiedToo(true)),
        (texts::CANCEL, Action::CloseWarning),
    ] {
        on_every_device(&state("damage-found"), false, |mut test, at| {
            test.press(texts::SETTINGS);
            test.screens.warn(Warning::Unverified);
            test.wait(1.0);
            assert_eq!(test.press(button), std::slice::from_ref(&answer), "{at}");
            let frame = test.settle();
            assert!(
                frame.control(texts::UNVERIFIED_TOO).is_some(),
                "{at}: the settings again"
            );
            assert!(frame.control(texts::CANCEL).is_none(), "{at}");
        });
    }
}

#[test]
fn a_list_is_turned_page_by_page() {
    let total = 2 * PAGE + 3;
    let mut test = Test::new(PHONE, Theme::Light, state("damage-found"));
    assert_eq!(test.screens.wanted(), None);
    assert_eq!(test.press(texts::SHOW_LIST), []);
    let list = test.shown.disks[0].list.expect("a list");
    for (button, first) in [
        (None, 0),
        (Some(texts::LATER), PAGE),
        (Some(texts::LATER), 2 * PAGE),
        (Some(texts::EARLIER), PAGE),
        (Some(texts::EARLIER), 0),
    ] {
        if let Some(button) = button {
            assert_eq!(test.press(button), []);
        }
        assert_eq!(test.screens.wanted(), Some((list, first)));
        test.shown = samples::with_list(state("damage-found"), first, total);
        let frame = test.settle();
        let last = (first + PAGE).min(total);
        let part = texts::part_of(first + 1, last, total);
        assert!(frame.has_text(&part), "at its top: {}", frame.text());
        assert!(begins_with(&frame, "Backup"), "{}", frame.text());
        assert_eq!(frame.control(texts::EARLIER).is_some(), first > 0);
        assert_eq!(frame.control(texts::LATER).is_some(), last < total);
    }
    assert_eq!(test.press(texts::BACK), []);
    assert_eq!(test.screens.wanted(), None);
}

#[test]
fn a_screen_opened_again_begins_at_its_top() {
    let shown = samples::with_list(state("damage-found"), 0, 2 * PAGE);
    for (open, top, below) in [
        (texts::SETTINGS, texts::FILES, texts::SHARE),
        (texts::SHOW_LIST, "Backup", texts::LATER),
    ] {
        let mut test = Test::new(SMALL, Theme::Light, shown.clone());
        for _ in 0..2 {
            test.press(open);
            let frame = test.settle();
            assert!(begins_with(&frame, top), "{open}: {}", frame.text());
            test.scroll_to(below);
            assert!(!begins_with(&test.settle(), top), "{open}: it scrolled");
            test.press(texts::BACK);
        }
    }
}

#[test]
fn each_warning_begins_at_its_top_and_the_screen_behind_it_keeps_its_place() {
    let mut test = Test::new(SMALL, Theme::Light, state("damage-found"));
    test.shown.text_scale = 2.0;
    test.press(texts::SETTINGS);
    let place = test.scroll_to(texts::SHARE);
    for _ in 0..2 {
        test.screens.resumed();
        test.screens.warn(Warning::Unverified);
        let frame = test.settle();
        assert!(begins_with(&frame, texts::WARNING), "{}", frame.text());
        test.scroll_to(texts::CANCEL);
        assert!(!begins_with(&test.settle(), texts::WARNING), "it scrolled");
        assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        let share = test.settle().control(texts::SHARE).map(|c| c.rect.center());
        assert_eq!(share, Some(place));
    }
}

#[test]
fn a_list_that_grew_keeps_its_place_and_a_shorter_one_begins_at_its_top() {
    let mut test = Test::new(PHONE, Theme::Light, state("damage-found"));
    let list = |first, total| samples::with_list(state("damage-found"), first, total);
    let number = test.shown.disks[0].list.expect("a list");
    test.shown = list(0, 2 * PAGE);
    test.press(texts::SHOW_LIST);
    test.press(texts::LATER);
    test.shown = list(PAGE, 2 * PAGE);
    let place = test.scroll_to(texts::EARLIER);

    // The button for more comes above this one, so the place is told by an entry.
    let last = format!("photo {}.jpg", 2 * PAGE - 1);
    let at = |frame: &Frame| {
        let entry = frame.texts.iter().find(|t| t.text == last);
        entry.map(|t| t.rect.top())
    };
    let before = at(&test.settle());
    assert!(before.is_some_and(|top| top < place.y));
    test.shown = list(PAGE, 2 * PAGE + 5);
    assert_eq!(at(&test.settle()), before, "it grew");
    assert_eq!(test.screens.wanted(), Some((number, PAGE)));

    // One entry less on the same page.
    test.shown = list(PAGE, 2 * PAGE - 1);
    let frame = test.settle();
    assert!(begins_with(&frame, "Backup"), "{}", frame.text());

    // So short that the page is no more: the app shows the first one.
    test.scroll_to(texts::EARLIER);
    test.shown = list(0, PAGE - 1);
    let frame = test.settle();
    assert!(begins_with(&frame, "Backup"), "{}", frame.text());
    assert_eq!(test.screens.wanted(), Some((number, 0)));
}

#[test]
fn the_first_screen_keeps_its_place_and_is_never_empty_after_disks_change() {
    let mut test = Test::new(PHONE, Theme::Light, samples::many());
    for disk in &mut test.shown.disks {
        disk.root = None;
        disk.list = None;
    }
    let last = test.shown.disks.last_mut().expect("a disk");
    last.root = Some("the last".into());
    let place = test.scroll_to(texts::OPEN_FILES);
    test.press(texts::SETTINGS);
    test.press(texts::BACK);
    let button = test
        .settle()
        .control(texts::OPEN_FILES)
        .map(|c| c.rect.center());
    assert_eq!(button, Some(place), "after the settings");

    // The others are unplugged: what is left fits on the screen.
    test.shown = state("open");
    let frame = test.settle();
    assert!(begins_with(&frame, "Holiday photos"), "{}", frame.text());
    test.shown = state("no-disk");
    let frame = test.settle();
    assert!(begins_with(&frame, texts::NO_DISK), "{}", frame.text());
}

#[test]
fn a_list_is_drawn_whole_on_every_device() {
    let shown = samples::with_list(state("damage-found"), PAGE, 3 * PAGE);
    on_every_device(&shown, true, |mut test, at| {
        test.press(texts::SHOW_LIST);
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        for text in [texts::LIST_IS, texts::LIST_FULL, texts::OPEN] {
            assert!(frame.has_text(text), "{at}: not {text:?}");
        }
        let list = shown.list.as_ref().expect("a list");
        for entry in &list.entries {
            for text in [
                Some(&entry.name),
                Some(&entry.wrong.text),
                entry.folder.as_ref(),
            ] {
                assert!(text.is_none_or(|t| frame.has_text(t)), "{at}: not {text:?}");
            }
        }
    });
}

#[test]
fn a_list_that_is_empty_or_no_longer_kept_says_so() {
    let mut test = Test::new(PHONE, Theme::Light, state("damage-found"));
    test.press(texts::SHOW_LIST);
    assert!(test.settle().has_text(texts::LIST_GONE));
    test.shown = samples::with_list(state("damage-found"), 0, 0);
    let frame = test.settle();
    assert!(frame.has_text(texts::LIST_EMPTY), "{}", frame.text());
    assert_eq!(names(&frame), [texts::BACK]);
}

#[test]
fn a_press_that_moves_away_asks_for_nothing() {
    let mut test = Test::new(PHONE, Theme::Light, state("open"));
    let frame = test.settle();
    let button: &Control = frame.control(texts::OPEN_FILES).expect("the button");
    assert_eq!(button.role, Role::Button);
    let at = button.rect.center();
    let away = vec2(at.x, 5.0).to_pos2();
    for events in [
        vec![Event::PointerMoved(at), finger(at, true)],
        vec![Event::PointerMoved(away)],
        vec![finger(away, false)],
    ] {
        assert_eq!(test.frame(events).action, None);
    }
    test.settle();
}

/// The button number @nth of those with @name pressed, and let go once the app shows @after: in the
/// frame that shows it first if @at_once, else later. What was asked for, and what is below the
/// finger at last.
fn hold(
    test: &mut Test,
    (name, nth): (&str, usize),
    after: &Shown,
    at_once: bool,
) -> (Vec<Action>, Option<String>) {
    let frame = test.settle();
    let mut buttons = frame.controls.iter().filter(|c| c.name == name);
    let at = buttons.nth(nth).expect("the button").rect.center();
    let down = test.frame(vec![Event::PointerMoved(at), finger(at, true)]);
    assert_eq!(down.action, None);
    test.shown = after.clone();
    if !at_once {
        test.settle();
    }
    let up = test.frame(vec![finger(at, false)]);
    let rest = [(); 3].map(|()| test.frame(Vec::new()).action);
    let actions = [up.action].into_iter().chain(rest).flatten().collect();
    let below = test.settle();
    let below = below.controls.iter().find(|c| c.rect.contains(at));
    (actions, below.map(|c| c.name.clone()))
}

/// A damaged disk whose list and root are its own.
fn numbered(name: &str) -> Disk {
    Disk {
        list: Some(u64::from(name.as_bytes()[0])),
        root: Some(name.into()),
        ..samples::damaged(name)
    }
}

fn on_a_high_screen(shown: &Shown) -> Test {
    Test::new(vec2(PHONE.x, HIGH), Theme::Light, shown.clone())
}

/// The disks with @names, on a high screen.
fn disks(names: &[&str]) -> Shown {
    Shown {
        disks: names.iter().map(|name| numbered(name)).collect(),
        ..Shown::default()
    }
}

/// What the button @name of the disk @of asks for: an action, or a list.
fn own(name: &str, of: &str) -> (Vec<Action>, Option<(u64, usize)>) {
    if name == texts::SHOW_LIST {
        (Vec::new(), Some((u64::from(of.as_bytes()[0]), 0)))
    } else {
        (vec![Action::OpenFiles(of.into())], None)
    }
}

#[test]
fn a_button_is_that_of_its_own_disk_by_finger_and_by_keyboard() {
    let all = ["X", "A", "B"];
    for name in [texts::OPEN_FILES, texts::SHOW_LIST] {
        for (nth, of) in all.into_iter().enumerate() {
            let mut test = on_a_high_screen(&disks(&all));
            let (asked, _) = hold(&mut test, (name, nth), &disks(&all), true);
            let got = (asked, test.screens.wanted());
            assert_eq!(got, own(name, of), "{name} of {of}, by finger");

            // The gear is first, then two buttons of each disk: its list, its files.
            let tabs = 2 + 2 * nth + usize::from(name == texts::OPEN_FILES);
            let key = |key, pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            let mut test = on_a_high_screen(&disks(&all));
            test.settle();
            let mut asked = Vec::new();
            for of in vec![Key::Tab; tabs].into_iter().chain([Key::Enter]) {
                asked.extend(test.frame(vec![key(of, true)]).action);
                asked.extend(test.frame(vec![key(of, false)]).action);
            }
            let got = (asked, test.screens.wanted());
            assert_eq!(got, own(name, of), "{name} of {of}, by keyboard");
        }
    }
}

#[test]
fn a_held_button_whose_disk_goes_and_comes_back_asks_for_nothing() {
    for name in [texts::OPEN_FILES, texts::SHOW_LIST] {
        for without in [&["X", "B"][..], &[]] {
            for frames_gone in [1, 5] {
                for frames_back in [0, 5] {
                    for finger_gone in [false, true] {
                        let mut test = on_a_high_screen(&disks(&["X", "A", "B"]));
                        let frame = test.settle();
                        let of_name = |c: &&Control| c.name == name;
                        let a = frame.controls.iter().filter(of_name).nth(1);
                        let at = a.expect("the button").rect.center();
                        test.frame(vec![Event::PointerMoved(at), finger(at, true)]);
                        let mut asked = Vec::new();
                        test.shown = disks(without);
                        for _ in 0..frames_gone {
                            asked.extend(test.frame(Vec::new()).action);
                        }
                        test.shown = disks(&["X", "A", "B"]);
                        for _ in 0..frames_back {
                            asked.extend(test.frame(Vec::new()).action);
                        }
                        let mut up = vec![finger(at, false)];
                        if finger_gone {
                            up.push(Event::PointerGone);
                        }
                        asked.extend(test.frame(up).action);
                        for _ in 0..3 {
                            asked.extend(test.frame(Vec::new()).action);
                        }
                        let what = format!("{name}, {without:?}, {frames_gone}, {frames_back}");
                        assert_eq!((asked, test.screens.wanted()), (vec![], None), "{what}");
                    }
                }
            }
        }
    }
}

#[test]
fn a_button_held_while_the_disks_change_is_not_another_disks() {
    let of = |names: &[&str], opening: &[&str]| Shown {
        disks: names.iter().map(|name| numbered(name)).collect(),
        opening: opening.iter().map(|device| (*device).to_string()).collect(),
        ..Shown::default()
    };
    let three = of(&["X", "A", "B"], &[]);
    for name in [texts::OPEN_FILES, texts::SHOW_LIST] {
        for at_once in [true, false] {
            for (what, before, after, nth) in [
                ("one opens", of(&["A", "B"], &["usb:3"]), three.clone(), 0),
                ("one above goes", three.clone(), of(&["A", "B"], &[]), 1),
                ("it goes itself", three.clone(), of(&["X", "B"], &[]), 1),
                ("all go", three.clone(), of(&[], &[]), 1),
            ] {
                let mut test = on_a_high_screen(&before);
                let (asked, below) = hold(&mut test, (name, nth), &after, at_once);
                let what = format!("{what}, {name}, at once {at_once}");
                assert_eq!(asked, [], "{what}");
                assert_eq!(test.screens.wanted(), None, "{what}");
                if nth == 1 && !after.disks.is_empty() {
                    assert_eq!(below.as_deref(), Some(name), "{what}: B's is there");
                }
            }
        }
    }
}

#[test]
fn a_button_held_while_its_own_disk_gets_a_list_is_not_the_one_of_the_list() {
    for at_once in [true, false] {
        let after = Shown {
            disks: vec![samples::damaged("A")],
            ..Shown::default()
        };
        let before = Shown {
            disks: vec![samples::disk("A")],
            ..Shown::default()
        };
        let mut test = on_a_high_screen(&before);
        let (asked, _) = hold(&mut test, (texts::OPEN_FILES, 0), &after, at_once);
        assert_eq!((asked, test.screens.wanted()), (vec![], None));
    }
}

#[test]
fn a_button_held_while_the_list_grows_is_not_the_other_one() {
    for at_once in [true, false] {
        let list = |total| samples::with_list(state("damage-found"), PAGE, total);
        let mut test = on_a_high_screen(&list(2 * PAGE));
        test.press(texts::SHOW_LIST);
        test.shown = samples::with_list(state("damage-found"), 0, 2 * PAGE);
        test.press(texts::LATER);
        test.shown = list(2 * PAGE);
        let wanted = test.screens.wanted();
        assert!(wanted.is_some_and(|(_, first)| first == PAGE));
        let grown = list(2 * PAGE + 5);
        let (asked, below) = hold(&mut test, (texts::EARLIER, 0), &grown, at_once);
        assert_eq!(below.as_deref(), Some(texts::LATER), "where it was");
        assert_eq!((asked, test.screens.wanted()), (vec![], wanted));
    }
}

#[test]
fn a_button_held_that_stays_at_its_place_is_pressed() {
    let shown = state("damage-found");
    let mut changed = shown.clone();
    changed.disks.push(samples::disk("below it"));
    for at_once in [true, false] {
        let mut test = on_a_high_screen(&shown);
        let (asked, _) = hold(&mut test, (texts::OPEN_FILES, 0), &changed, at_once);
        let root = shown.disks[0].root.clone().expect("a root");
        assert_eq!(asked, [Action::OpenFiles(root)]);
    }
}

#[test]
fn a_file_that_never_opens_has_a_warning_with_one_button() {
    // With the title, to the letter as it was written with the owner's warning (plan-damage D12).
    const WRITTEN: &str = "This file could not be fully verified. Part of the disk's index is \
        damaged or could not be read. Parts of this file may be missing, and bcachefs can't tell whether \
        they are. That is why it does not open, even if files that can't be verified are allowed.";
    let whole = format!("{} {}", texts::WARNING, texts::UNCHECKED_IS);
    assert_eq!(whole, WRITTEN);
    on_every_device(&state("damage-found"), true, |mut test, at| {
        test.screens.warn(Warning::Unchecked(None));
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        assert!(
            frame.has_text(texts::UNCHECKED_IS),
            "{at}: {}",
            frame.text()
        );
        assert_eq!(names(&frame), [texts::CLOSE], "{at}");
        assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning], "{at}");
        assert!(test.settle().control(texts::CLOSE).is_none(), "{at}");
    });
}

fn with_disks(disks: Vec<Disk>) -> Shown {
    Shown {
        disks,
        ..Shown::default()
    }
}

fn start(name: &str, open: u64) -> Action {
    Action::StartRescue {
        open,
        root: format!("{name}:zeroes"),
    }
}

#[test]
fn a_disk_that_cannot_have_the_rescue_shows_nothing_of_it() {
    for (name, state) in samples::states() {
        if state.disks.iter().any(|disk| disk.rescue.is_some()) {
            continue;
        }
        let mut test = on_a_high_screen(&state);
        for which in [
            None,
            Some(Warning::Unchecked(Some(1))),
            Some(Warning::Damaged(Some(1))),
        ] {
            if let Some(which) = which {
                test.screens.warn(which);
            }
            let frame = test.settle();
            let text = format!("{}{:?}", frame.text(), names(&frame)).to_lowercase();
            assert!(!text.contains("rescue"), "{name}, {which:?}: {text}");
            test.screens.back();
            test.screens.resumed();
        }
    }
}

#[test]
fn the_rescue_begins_only_after_its_warning_was_there_for_a_second() {
    on_every_device(&state("rescue-offered"), true, |mut test, at| {
        test.device
            .ctx
            .set_missing_glyph_policy(MissingGlyphPolicy::Panic);
        assert_eq!(test.press(texts::RESCUE), [], "{at}");
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        assert!(frame.has_text(&texts::rescue_of("Backup")), "{at}");
        assert!(frame.has_text(texts::RESCUE_IS), "{at}");
        assert_eq!(names(&frame), [texts::SHOW_RESCUED, texts::CANCEL], "{at}");
        // Seen anew, as drawing it may have taken long.
        test.screens.not_seen();
        assert_eq!(test.press(texts::SHOW_RESCUED), [], "{at}: at once");
        test.wait(1.0);
        let asked = test.press(texts::SHOW_RESCUED);
        assert_eq!(asked, [start("Backup", 1)], "{at}");
        assert!(test.settle().control(texts::RESCUE).is_some(), "{at}");
    });
}

#[test]
fn the_warning_before_the_rescue_is_cancelled_with_nothing_left_of_it() {
    for by_button in [true, false] {
        let mut test = Test::new(PHONE, Theme::Light, state("rescue-offered"));
        let first = names(&test.settle()).join(", ");
        test.press(texts::RESCUE);
        if by_button {
            assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        } else {
            test.settle();
            assert!(test.screens.back());
        }
        assert_eq!(names(&test.settle()).join(", "), first);
        // It was no warning about a file: the next one of those still comes over the screen.
        test.screens.warn(Warning::Unverified);
        assert!(test.settle().has_text(texts::WARNING_IS));
    }
}

#[test]
fn a_refused_file_does_not_take_the_place_of_the_warning_before_the_rescue() {
    let mut test = Test::new(PHONE, Theme::Light, state("rescue-offered"));
    test.press(texts::RESCUE);
    test.screens.warn(Warning::Damaged(Some(1)));
    test.screens.warn(Warning::Unverified);
    assert!(test.settle().has_text(texts::RESCUE_IS));
    assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
    assert_eq!(test.press(texts::ABOUT_REFUSED), []);
    assert!(test.settle().has_text(texts::WARNING_IS));
}

#[test]
fn a_disk_that_goes_while_its_rescue_is_asked_for_is_told_and_nothing_begins() {
    let mut stopped = state("rescue-offered");
    stopped.disks[0].rescue = None;
    let again = with_disks(vec![samples::rescuable("Backup", 2, None)]);
    for after in [state("no-disk"), stopped, again] {
        for at_once in [true, false] {
            let mut test = on_a_high_screen(&state("rescue-offered"));
            test.press(texts::RESCUE);
            test.wait(1.0);
            let (asked, _) = hold(&mut test, (texts::SHOW_RESCUED, 0), &after, at_once);
            assert_eq!(asked, []);
            test.frame(vec![Event::PointerGone]);
            let frame = test.settle();
            assert!(frame.has_text(texts::RESCUE_GONE), "{}", frame.text());
            assert_eq!(names(&frame), [texts::CLOSE]);
            assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
            assert!(!test.settle().has_text(texts::RESCUE_GONE));
        }
    }
}

#[test]
fn a_file_that_is_not_given_out_leads_to_the_rescue_if_a_disk_can_have_it() {
    for (which, title, alone, offered, told) in [
        (
            Warning::Unchecked(Some(1)),
            texts::WARNING,
            texts::UNCHECKED_IS,
            texts::UNCHECKED_RESCUE,
            texts::REFUSED,
        ),
        (
            Warning::Damaged(Some(1)),
            texts::NOT_WHOLE,
            texts::NOT_WHOLE_IS,
            texts::NOT_WHOLE_RESCUE,
            texts::REFUSED_NOT_WHOLE,
        ),
    ] {
        on_every_device(&state("rescue-offered"), true, |mut test, at| {
            test.screens.warn(which);
            let frame = test.settle();
            check_layout(&frame, test.device.ctx.content_rect().width(), at);
            assert!(frame.has_text(title) && frame.has_text(offered), "{at}");
            assert!(!frame.has_text(alone), "{at}");
            assert_eq!(names(&frame), [texts::RESCUE, texts::CLOSE], "{at}");
            assert_eq!(test.press(texts::RESCUE), [], "{at}");
            assert!(test.settle().has_text(texts::RESCUE_IS), "{at}");
            test.wait(1.0);
            let asked = test.press(texts::SHOW_RESCUED);
            assert_eq!(asked, [start("Backup", 1)], "{at}");
            assert!(!test.settle().has_text(told), "{at}: the way was taken");
        });
        // No disk can have it: what is said is true without it.
        let mut test = Test::new(PHONE, Theme::Light, state("damage-found"));
        test.screens.warn(which);
        let frame = test.settle();
        assert!(frame.has_text(alone), "{}", frame.text());
        assert_eq!(names(&frame), [texts::CLOSE]);
        assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
        assert!(test.settle().has_text(told));
        // It is on already: no second warning.
        test.shown = state("rescue-on");
        test.press(texts::ABOUT_REFUSED);
        let files = [Action::OpenFiles("Backup:zeroes".into())];
        assert_eq!(test.press(texts::SHOW_RESCUED), files);
        assert!(!test.settle().has_text(told));
    }
}

#[test]
fn of_several_disks_only_the_one_of_the_file_is_offered_by_its_name() {
    let mut far = samples::rescuable("C", 4, None);
    far.place = texts::place("another", "sdb");
    let disks = with_disks(vec![
        samples::rescuable("A", 1, None),
        samples::disk("not damaged"),
        samples::rescuable("B", 2, Some(true)),
        samples::rescuable("C", 3, None),
        far.clone(),
    ]);
    let a = texts::of_disk(texts::RESCUE, "A");
    let b = texts::of_disk(texts::SHOW_RESCUED, "B");
    let far = texts::with_place("C", &far.place);
    let c = texts::of_disk(texts::RESCUE, &far);
    for of in [Warning::Damaged, Warning::Unchecked] {
        for (open, button) in [(1, &a), (2, &b), (4, &c)] {
            let mut test = on_a_high_screen(&disks);
            test.screens.warn(of(Some(open)));
            assert_eq!(names(&test.settle()), [button.as_str(), texts::CLOSE]);
        }
        // Its disk is gone, or it is in no rescue place: nothing of the others.
        for open in [Some(9), None] {
            let mut test = on_a_high_screen(&disks);
            test.screens.warn(of(open));
            assert_eq!(names(&test.settle()), [texts::CLOSE], "{open:?}");
        }
    }
    let mut test = on_a_high_screen(&disks);
    test.screens.warn(Warning::Damaged(Some(4)));
    test.press(&c);
    assert!(test.settle().has_text(&texts::rescue_of(&far)));
    test.wait(1.0);
    assert_eq!(test.press(texts::SHOW_RESCUED), [start("C", 4)]);
}

#[test]
fn a_refusal_while_the_warning_of_another_file_is_open_waits_one_of_each_kind() {
    let [first, second] = [1, 2].map(|open| Warning::Damaged(Some(open)));
    let unchecked = Warning::Unchecked(None);
    let disks = with_disks(vec![
        samples::rescuable("A", 1, None),
        samples::rescuable("B", 2, None),
    ]);
    // The lines that lead to a warning, by which of the two texts they have.
    let lines = |test: &mut Test| {
        let frame = test.settle();
        [texts::REFUSED, texts::REFUSED_NOT_WHOLE].map(|line| frame.has_text(line))
    };

    // The one with something to decide comes first, and the open one is not lost.
    let mut test = on_a_high_screen(&disks);
    test.screens.warn(first);
    test.screens.warn(unchecked);
    test.screens.warn(Warning::Unverified);
    assert!(test.settle().has_text(texts::WARNING_IS));
    assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
    assert_eq!(lines(&mut test), [true, true]);
    // Once such files are allowed the line leads to those that do not open then either.
    test.shown.unverified_too = true;
    assert_eq!(lines(&mut test), [true, true]);
    test.press(texts::ABOUT_REFUSED);
    assert!(test.settle().has_text(texts::UNCHECKED_IS));

    // Of two damaged files the newer one stays, also when the older one's warning is closed after it.
    let mut test = on_a_high_screen(&disks);
    test.screens.warn(first);
    test.screens.warn(second);
    let [a, b] = ["A", "B"].map(|name| texts::of_disk(texts::RESCUE, name));
    assert_eq!(names(&test.settle()), [a.as_str(), texts::CLOSE]);
    assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
    assert_eq!(lines(&mut test), [false, true]);
    test.press(texts::ABOUT_REFUSED);
    assert_eq!(names(&test.settle()), [b.as_str(), texts::CLOSE]);

    // The rescue of one disk does not answer for the other.
    let mut test = on_a_high_screen(&disks);
    test.screens.warn(first);
    test.screens.warn(second);
    test.press(&a);
    test.wait(1.0);
    assert_eq!(test.press(texts::SHOW_RESCUED), [start("A", 1)]);
    assert_eq!(lines(&mut test), [false, true]);
}

#[test]
fn a_rescue_that_is_on_is_changed_and_ended_beside_its_disk() {
    for all in [false, true] {
        let on = with_disks(vec![samples::rescuable("Backup", 4, Some(all))]);
        on_every_device(&on, false, |mut test, at| {
            let asked = test.press(texts::ALL_FILES);
            assert_eq!(asked, [Action::RescueAll { open: 4, all: !all }], "{at}");
            test.scroll_to(texts::ALL_FILES);
            let is = test.settle().control(texts::ALL_FILES).and_then(|c| c.on);
            assert_eq!(is, Some(all), "{at}: not before the app did it");
            let files = [Action::OpenFiles("Backup:zeroes".into())];
            assert_eq!(test.press(texts::SHOW_RESCUED), files, "{at}");
            let asked = test.press(texts::END_RESCUE);
            assert_eq!(asked, [Action::EndRescue(4)], "{at}");
        });
    }
}

#[test]
fn what_is_held_of_a_rescue_is_not_that_of_another_disk() {
    for (name, on) in [
        (texts::RESCUE, None),
        (texts::ALL_FILES, Some(false)),
        (texts::SHOW_RESCUED, Some(false)),
        (texts::END_RESCUE, Some(false)),
    ] {
        let [a, b] = [("A", 1), ("B", 2)].map(|(name, open)| samples::rescuable(name, open, on));
        for at_once in [true, false] {
            let mut test = on_a_high_screen(&with_disks(vec![a.clone(), b.clone()]));
            let after = with_disks(vec![b.clone()]);
            let (asked, _) = hold(&mut test, (name, 0), &after, at_once);
            assert_eq!(asked, [], "{name}, at once {at_once}");
            assert!(!test.settle().has_text(texts::RESCUE_IS), "{name}");
        }
    }
}

#[test]
fn a_warning_that_takes_the_place_of_another_is_not_answered_by_a_press_on_that() {
    let mut test = on_a_high_screen(&state("open"));
    test.screens.warn(Warning::Unchecked(None));
    let at = test.scroll_to(texts::CLOSE);
    test.frame(vec![Event::PointerMoved(at), finger(at, true)]);
    test.screens.warn(Warning::Unverified);
    assert_eq!(test.frame(vec![finger(at, false)]).action, None);
    let frame = test.settle();
    assert_eq!(names(&frame), [texts::OPEN_ANYWAY, texts::CANCEL]);
}

#[test]
fn the_warning_with_the_button_stays_when_the_other_one_comes() {
    let mut test = Test::new(PHONE, Theme::Light, state("open"));
    test.screens.warn(Warning::Unverified);
    test.screens.warn(Warning::Unchecked(None));
    let frame = test.settle();
    assert_eq!(names(&frame), [texts::OPEN_ANYWAY, texts::CANCEL]);
    assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
    assert!(test.settle().control(texts::CLOSE).is_none());
}

#[test]
fn what_allows_such_files_cannot_be_pressed_before_the_warning_was_there_for_a_second() {
    let mut test = Test::new(PHONE, Theme::Light, state("open"));
    test.screens.warn(Warning::Unverified);
    assert_eq!(test.press(texts::OPEN_ANYWAY), [], "at once");
    // A finger put down too early and lifted late.
    let at = test.scroll_to(texts::OPEN_ANYWAY);
    test.frame(vec![Event::PointerMoved(at), finger(at, true)]);
    test.wait(1.0);
    assert_eq!(test.frame(vec![finger(at, false)]).action, None);
    test.frame(vec![Event::PointerGone]);
    // It is not on the screen any more, and then it is again.
    test.screens.not_seen();
    assert_eq!(test.press(texts::OPEN_ANYWAY), [], "seen anew");
    test.wait(1.0);
    let asked = test.press(texts::OPEN_ANYWAY);
    assert_eq!(asked, [Action::SetUnverifiedToo(true)]);
    // What changes nothing can be pressed at once.
    test.screens.warn(Warning::Unverified);
    assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
}

#[test]
fn a_later_warning_has_to_be_looked_at_as_the_first_one() {
    const OPEN: Option<u64> = Some(1);
    type Step = fn(&mut Test);
    fn warn(test: &mut Test, which: Warning) {
        // Not back in the app, which would begin anew by itself.
        test.screens.disk_opened();
        test.screens.warn(which);
    }
    let press = |test: &mut Test, name: &str| assert!(test.press(name).len() <= 1);
    // Each warning, and the button that leaves it.
    let firsts: [(Step, &str); 4] = [
        (|test| warn(test, Warning::Unverified), texts::CANCEL),
        (|test| warn(test, Warning::Unchecked(OPEN)), texts::CLOSE),
        (|test| warn(test, Warning::Damaged(OPEN)), texts::CLOSE),
        (|test| drop(test.press(texts::RESCUE)), texts::CANCEL),
    ];
    let allow = Action::SetUnverifiedToo(true);
    let seconds: [(Step, &str, Action); 2] = [
        (firsts[0].0, texts::OPEN_ANYWAY, allow.clone()),
        (firsts[3].0, texts::SHOW_RESCUED, start("Backup", 1)),
    ];
    let guarded = |test: &mut Test, button: &str, does: &Action, at: &str| {
        assert_eq!(test.press(button), [], "{at}: at once");
        test.wait(1.0);
        assert_eq!(
            test.press(button),
            std::slice::from_ref(does),
            "{at}: after a second"
        );
    };
    for (i, (first, leave)) in firsts.iter().enumerate() {
        for (second, button, does) in &seconds {
            let mut test = on_a_high_screen(&state("rescue-offered"));
            first(&mut test);
            test.wait(2.0);
            press(&mut test, leave);
            second(&mut test);
            guarded(&mut test, button, does, &format!("{i}, {button}"));
        }
    }
    // Without the first screen between them.
    for which in [Warning::Unchecked(OPEN), Warning::Damaged(OPEN)] {
        let at = format!("{which:?}");
        let mut test = on_a_high_screen(&state("rescue-offered"));
        warn(&mut test, which);
        test.wait(2.0);
        press(&mut test, texts::RESCUE);
        guarded(&mut test, texts::SHOW_RESCUED, &start("Backup", 1), &at);
        let mut test = on_a_high_screen(&state("rescue-offered"));
        warn(&mut test, which);
        test.wait(2.0);
        test.screens.warn(Warning::Unverified);
        guarded(&mut test, texts::OPEN_ANYWAY, &allow, &at);
    }
}

#[test]
fn a_frame_comes_when_the_warning_can_be_answered() {
    let ctx = Context::default();
    look::set_font(&ctx, FONT.to_vec());
    let mut screens = Screens::default();
    screens.warn(Warning::Unverified);
    let mut after = |time: f64| {
        let input = RawInput {
            time: Some(time),
            ..RawInput::default()
        };
        let (output, _) = screens.frame(&ctx, input, &Shown::default());
        let delays = output.viewport_output.values().map(|v| v.repaint_delay);
        let delay = delays.min().expect("a window");
        output.drop_without_applying_deltas();
        delay.as_secs_f64()
    };
    // egui draws the first ones one after the other.
    for i in 0..5 {
        after(f64::from(i) / 100.0);
    }
    assert!(after(0.5) <= 0.5);
    after(1.0);
    after(1.01);
    assert!(after(1.02) > 1.0, "at rest");
}

#[test]
fn once_a_warning_was_closed_a_line_leads_to_the_next() {
    for by_button in [true, false] {
        let mut test = Test::new(PHONE, Theme::Light, state("open"));
        test.screens.warn(Warning::Unverified);
        if by_button {
            assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        } else {
            test.settle();
            assert!(test.screens.back());
        }
        for which in [Warning::Unverified, Warning::Unchecked(None)] {
            test.screens.warn(which);
            let frame = test.settle();
            assert!(!frame.has_text(texts::WARNING), "{}", frame.text());
            assert!(frame.has_text(texts::REFUSED), "{}", frame.text());
            assert!(frame.control(texts::OPEN_ANYWAY).is_none());
        }
        // To the warning, not to what it allows, and that has to be looked at again.
        assert_eq!(test.press(texts::ABOUT_REFUSED), []);
        assert!(test.settle().has_text(texts::WARNING_IS));
        assert_eq!(test.press(texts::OPEN_ANYWAY), []);
        assert_eq!(test.press(texts::CANCEL), [Action::CloseWarning]);
        assert!(test.settle().has_text(texts::REFUSED));
        // Once such files open, the line leads to the one that does not open then either.
        test.shown.unverified_too = true;
        assert!(test.settle().has_text(texts::REFUSED));
        assert_eq!(test.press(texts::ABOUT_REFUSED), []);
        assert!(test.settle().has_text(texts::UNCHECKED_IS));
        assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
        test.shown.unverified_too = false;
        for anew in [Screens::resumed, Screens::disk_opened] {
            anew(&mut test.screens);
            test.screens.warn(Warning::Unchecked(None));
            assert!(test.settle().has_text(texts::UNCHECKED_IS));
            assert_eq!(test.press(texts::CLOSE), [Action::CloseWarning]);
        }
    }
}

#[test]
fn the_line_that_leads_to_a_warning_is_drawn_whole_on_every_device() {
    on_every_device(&state("damage-found"), true, |mut test, at| {
        test.screens.warn(Warning::Unverified);
        assert!(test.screens.back());
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        assert!(frame.has_text(texts::REFUSED), "{at}");
        assert!(frame.control(texts::ABOUT_REFUSED).is_some(), "{at}");
    });
}

#[test]
fn settings_that_are_not_saved_are_told_beside_them_until_they_are() {
    on_every_device(&state("settings-not-saved"), true, |mut test, at| {
        test.press(texts::SETTINGS);
        let frame = test.settle();
        check_layout(&frame, test.device.ctx.content_rect().width(), at);
        assert!(frame.has_text(texts::NOT_SAVED), "{at}");
        let place = frame.control(texts::UNVERIFIED_TOO).map(|c| c.rect);
        test.shown.unsaved = false;
        let frame = test.settle();
        assert!(!frame.has_text(texts::NOT_SAVED), "{at}");
        let now = frame.control(texts::UNVERIFIED_TOO).map(|c| c.rect);
        assert_eq!(now, place, "{at}: it does not move");
    });
}

#[test]
fn another_app_is_told_the_name_under_the_apps_icon() {
    let strings = include_str!("../../app/src/main/res/values/strings.xml");
    let (_, name) = strings.split_once("name=\"app_name\">").expect("a name");
    let (name, _) = name.split_once('<').expect("its end");
    let told = texts::APP_TELLS_MORE;
    assert!(told.contains(&format!("\"{name}\"")), "{name}: {told}");
}

#[test]
fn the_option_is_explained_without_a_promise_or_a_number() {
    let text = texts::ABOUT_UNVERIFIED_TOO;
    for part in [
        "index",
        "probably fine",
        "a few may be wrong",
        "damaged still",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    assert!(!text.contains(|c: char| c.is_ascii_digit()), "{text}");
    for text in [
        text,
        texts::WARNING_IS,
        texts::UNCHECKED_IS,
        texts::UNCHECKED_RESCUE,
        texts::NOT_WHOLE_IS,
        texts::NOT_WHOLE_RESCUE,
        texts::RESCUE_IS,
        texts::RESCUE_GONE,
    ] {
        assert!(!text.contains("  ") && !text.contains('\n'), "{text}");
    }
}

#[test]
fn without_a_font_nothing_fails() {
    let ctx = Context::default();
    let mut screens = Screens::default();
    let (output, action) = screens.frame(&ctx, RawInput::default(), &state("damage-found"));
    output.drop_without_applying_deltas();
    assert_eq!(action, None);
    look::set_font(&ctx, FONT.to_vec());
    let (output, _) = screens.frame(&ctx, RawInput::default(), &state("damage-found"));
    output.drop_without_applying_deltas();
}

#[test]
fn a_picture_of_a_screen_shows_its_text() {
    let mut test = Test::new(PHONE, Theme::Light, state("open"));
    let frame = test.settle();
    let title = frame.texts.iter().find(|t| t.text == "Holiday photos");
    let title = title.expect("the disk's name").rect;
    let picture = test.device.picture(frame);
    assert_eq!((picture.width, picture.height), (720, 1480));
    let dark = |x: f32, y: f32| {
        picture.pixels[(y * 2.0) as usize * picture.width + (x * 2.0) as usize].r() < 128
    };
    let inked = |from: f32, to: f32| {
        let rows = (from as usize..to as usize).map(|y| y as f32);
        rows.flat_map(|y| {
            (title.left() as usize..title.right() as usize).map(move |x| (x as f32, y))
        })
        .filter(|(x, y)| dark(*x, *y))
        .count()
    };
    assert!(
        inked(title.top(), title.bottom()) > 50,
        "letters where the name is"
    );
    assert_eq!(inked(700.0, 730.0), 0, "nothing at the bottom");
}

#[test]
fn no_text_promises_a_sound_disk() {
    let texts = include_str!("../src/texts.rs").lines();
    for line in texts.filter(|line| !line.trim_start().starts_with("//")) {
        let line = line.to_lowercase();
        for word in [
            "clean",
            "healthy",
            "sound",
            "is fine",
            "no errors",
            "all right",
        ] {
            assert!(!line.contains(word), "{word}: {line}");
        }
    }
}
