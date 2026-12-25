// SPDX-License-Identifier: GPL-2.0-only
//! The screens without a surface: what fingers and the window become, when a frame is due, and when
//! the plain text takes over. Presses are made as Android tells them.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

use abfs_ui::egui::epaint::Primitive;
use abfs_ui::egui::{Color32, Pos2, Rect, TextureId, Vec2, pos2, vec2};
use abfs_ui::{Screens, Shown, texts};
use abfs_ui_sim::{Device, Frame, samples};

use super::*;
use crate::settings::{Asked, Settings};
use crate::state::{Access, Disk, DiskState};

const FONT: &[u8] = epaint_default_fonts::UBUNTU_LIGHT;
const SIZE: Vec2 = vec2(360.0, 740.0);
const DENSITY: f32 = 2.0;
const PIXELS: [i32; 2] = [720, 1480];

const DOWN: i32 = 0;
const UP: i32 = 1;
const MOVE: i32 = 2;
const CANCEL: i32 = 3;
const SECOND_DOWN: i32 = 5;
const SECOND_UP: i32 = 6;

/// The longest side of a picture that a [`Fake`] takes: less than egui's own guess, 2048.
const SIDE: usize = 1024;

/// What a [`Fake`] was told.
#[derive(Default)]
struct Told {
    frames: AtomicUsize,
    /// How often it got a whole picture of letters.
    letters: AtomicUsize,
    /// So many frames from now on fail.
    fail: AtomicU32,
    /// Of the last frame.
    painted: Mutex<Option<Painted>>,
}

impl Told {
    fn painted(&self) -> Painted {
        let painted = self.painted.lock().expect("no frame panicked");
        painted.expect("a frame")
    }
}

/// What a frame puts on the surface.
#[derive(Debug, Clone, Copy)]
struct Painted {
    /// The part of the surface it changes, in points.
    bounds: Rect,
    /// The colour behind everything.
    behind: Color32,
}

impl Painted {
    fn of(primitives: &[ClippedPrimitive]) -> Painted {
        let mut bounds = Rect::NOTHING;
        let mut behind = None;
        for one in primitives {
            let Primitive::Mesh(mesh) = &one.primitive else {
                panic!("not a mesh");
            };
            bounds = bounds.union(mesh.calc_bounds().intersect(one.clip_rect));
            let mut colors = mesh.vertices.iter().map(|vertex| vertex.color);
            behind = behind.or_else(|| colors.find(|color| color.is_opaque()));
        }
        Painted {
            bounds,
            behind: behind.expect("a colour that hides what was there"),
        }
    }
}

/// Paints nothing.
struct Fake(Arc<Told>);

impl Paint for Fake {
    fn max_texture_side(&self) -> usize {
        SIDE
    }

    fn paint(
        &mut self,
        size: [u32; 2],
        scale: f32,
        primitives: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
    ) -> Result<(), String> {
        assert_eq!((size, scale), ([720, 1480], DENSITY));
        assert!(!primitives.is_empty(), "an empty screen");
        for sent in textures.set.values().flatten() {
            let (width, height) = (sent.image.width(), sent.image.height());
            assert!(width <= SIDE && height <= SIDE, "{width} x {height}");
        }
        *self.0.painted.lock().expect("no frame panicked") = Some(Painted::of(primitives));
        self.0.frames.fetch_add(1, Ordering::SeqCst);
        let letters = textures.set.get(&TextureId::default());
        if letters.is_some_and(|sent| sent.iter().any(|one| one.pos.is_none())) {
            self.0.letters.fetch_add(1, Ordering::SeqCst);
        }
        let fails = self.0.fail.load(Ordering::SeqCst);
        if fails > 0 {
            self.0.fail.store(fails - 1, Ordering::SeqCst);
            return Err("no more memory".into());
        }
        Ok(())
    }
}

struct Test {
    view: View,
    told: Arc<Told>,
    snapshot: Snapshot,
    now: f64,
}

impl Test {
    fn new() -> Test {
        let told = Arc::new(Told::default());
        let mut view = View {
            window: Window::new(DENSITY, 1.0, false, [0; 4]),
            ..View::default()
        };
        view.created(Box::new(Fake(Arc::clone(&told))), FONT.to_vec());
        Test {
            view,
            told,
            snapshot: asked(),
            now: 1.0,
        }
    }

    fn draw(&mut self) -> Result<Next, String> {
        self.now += 0.02;
        self.view
            .draw(self.now, PIXELS, self.snapshot.clone(), |_, _, _| None)
    }

    /// Frames until none is due.
    fn settle(&mut self) -> Next {
        for _ in 0..200 {
            let next = self.draw().expect("drawn");
            if next != Next::Draw {
                return next;
            }
        }
        panic!("the screen does not come to rest");
    }

    fn due(&self) -> Next {
        self.view.due(self.now, &self.snapshot)
    }

    fn touch(&mut self, action: i32, at: Pos2) {
        self.view.touch(action, 0, at.x * DENSITY, at.y * DENSITY);
    }

    fn tap(&mut self, at: Pos2) {
        self.touch(DOWN, at);
        self.draw().expect("drawn");
        self.touch(UP, at);
        self.settle();
    }

    fn frames(&self) -> usize {
        self.told.frames.load(Ordering::SeqCst)
    }

    fn letters(&self) -> usize {
        self.told.letters.load(Ordering::SeqCst)
    }
}

/// The app's screen, drawn by @view.
fn ui_of(view: View) -> Ui {
    Ui(Mutex::new(State::Drawing(Box::new(view))))
}

/// A place on a button that opens a disk's files. Where one is depends on the texts above it: a tap
/// at each place.
fn files_button(test: &mut Test) -> Pos2 {
    let mut places = (1..20).map(|y| pos2(180.0, 37.0 * y as f32));
    let at = places.find(|at| {
        test.view.screen.back();
        test.tap(*at);
        test.view.waiting.take().is_some()
    });
    at.expect("a button")
}

fn open_disk() -> Snapshot {
    Snapshot {
        disks: vec![Disk {
            root_id: "id".into(),
            title: "Backup".into(),
            device: "usb:1".into(),
            size: 0,
            access: Access::Open,
            state: DiskState::NoDamageRecorded,
            not_removed_safely: false,
            listed: None,
        }],
        ..asked()
    }
}

/// Of a user who was asked for notifications before.
fn asked() -> Snapshot {
    Snapshot {
        settings: Settings {
            notices_asked: Asked::Done,
            ..Settings::default()
        },
        ..Snapshot::default()
    }
}

/// Screens of tools/ui on a device of the same size: they tell where something is, and what a
/// finger does.
struct Seen {
    device: Device,
    screens: Screens,
    shown: Shown,
    finger: Finger,
}

impl Seen {
    fn new(state: &str) -> Seen {
        let mut states = samples::states().into_iter();
        let (_, shown) = states.find(|(is, _)| *is == state).expect("a sample");
        Seen::of(shown)
    }

    fn of(shown: Shown) -> Seen {
        Seen {
            device: Device::new(FONT, SIZE, DENSITY, Theme::Light),
            screens: Screens::default(),
            shown,
            finger: Finger::default(),
        }
    }

    /// The frame after these masked actions of the pointer 0.
    fn frame(&mut self, actions: &[(i32, Pos2)]) -> Frame {
        let finger = &mut self.finger;
        let events = actions.iter().flat_map(|(a, at)| finger.event(*a, 0, *at));
        let events = events.collect();
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.frame(events, &mut draw)
    }

    /// As the app does at the start: without it the first drag does not scroll.
    fn touch_screen(&mut self) {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.frame(vec![input::touch_screen()], &mut draw);
    }

    fn settle(&mut self) -> Frame {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        self.device.settle(&mut draw)
    }

    /// The pixels of the screen after a second without a touch of its own.
    fn picture(&mut self) -> Vec<Color32> {
        let (screens, shown) = (&mut self.screens, &self.shown);
        let mut draw = |ctx: &Context, input: RawInput| screens.frame(ctx, input, shown);
        let frame = self.device.wait(1.0, &mut draw);
        self.device.picture(frame).pixels
    }

    fn place(&mut self, name: &str) -> Rect {
        let frame = self.settle();
        let control = frame.control(name);
        control.unwrap_or_else(|| panic!("no {name}")).rect
    }
}

#[test]
fn the_window_is_what_the_bars_leave_of_it() {
    let area = |insets, size| Window::new(2.0, 1.0, false, insets).area(size);
    let rect = |l, t, r, b| Rect::from_min_max(pos2(l, t), pos2(r, b));
    assert_eq!(area([0; 4], [720, 1480]), rect(0.0, 0.0, 360.0, 740.0));
    assert_eq!(
        area([10, 48, 20, 96], [720, 1480]),
        rect(5.0, 24.0, 350.0, 692.0)
    );
    // A bar cannot stick out, nor cover the whole of a side.
    assert_eq!(area([-10, 0, 0, 0], [720, 1480]).left(), 0.0);
    assert_eq!(
        area([400, 48, 320, i32::MAX], [720, 1480]),
        rect(0.0, 0.0, 360.0, 740.0)
    );
}

#[test]
fn a_density_no_screen_has_is_not_used() {
    for (given, is) in [
        (2.75, 2.75),
        // The most that Android itself has.
        (4.0, 4.0),
        (0.0, 1.0),
        (-2.0, 1.0),
        (1e9, 1.0),
        (f32::NAN, 1.0),
        (f32::INFINITY, 1.0),
    ] {
        let window = Window::new(given, 1.0, false, [0; 4]);
        assert_eq!(window.density, is, "{given}");
    }
}

#[test]
fn what_android_says_of_the_window_is_in_the_next_frame() {
    let Test { view, told, .. } = Test::new();
    let ui = ui_of(view);
    let whole = Rect::from_min_size(Pos2::ZERO, SIZE);
    let between_bars = Rect::from_min_max(pos2(5.0, 24.0), pos2(350.0, 692.0));
    for (night, insets, area) in [
        (false, [0; 4], whole),
        (true, [10, 48, 20, 96], between_bars),
        (false, [10, 48, 20, 96], between_bars),
    ] {
        ui.window(Window::new(DENSITY, 1.0, night, insets));
        assert_ne!(ui.draw(PIXELS[0], PIXELS[1]), Next::Text);
        let Painted { bounds, behind } = told.painted();
        // An edge is soft.
        assert!(area.expand(1.0).contains_rect(bounds), "{bounds:?}");
        assert!(bounds.expand(1.0).contains_rect(area), "{bounds:?}");
        assert_eq!(behind.r() < 128, night, "{behind:?}");
    }
}

#[test]
fn the_text_is_as_large_as_the_system_has_it() {
    let cancel = |text_scale| {
        let mut seen = Seen::new("no-disk");
        seen.shown.text_scale = text_scale;
        seen.screens.warn(abfs_ui::Warning::Unverified);
        seen.place(texts::CANCEL)
    };
    let (usual, large) = (cancel(1.0), cancel(1.5));
    let at = large.center();
    assert!(usual.bottom() + 10.0 < at.y, "{usual:?} {large:?}");
    assert!(at.y < SIZE.y, "{large:?}");
    let mut test = Test::new();
    test.view.window = Window::new(DENSITY, 1.5, false, [0; 4]);
    test.settle();
    test.snapshot.refused.unverified = 1;
    test.settle();
    assert!(is_warned(&test));
    test.tap(at);
    assert!(!is_warned(&test), "the button is where large text puts it");
}

#[test]
fn a_surface_without_a_size_is_not_drawn_on() {
    assert_eq!(input::pixels([1, 2]), Some([1, 2]));
    let mut test = Test::new();
    for size in [[0, 5], [5, 0], [-1, 5], [5, i32::MIN]] {
        assert_eq!(input::pixels(size), None, "{size:?}");
        let next = test
            .view
            .draw(1.0, size, Snapshot::default(), |_, _, _| None);
        assert_eq!(next, Ok(Next::Ask(LOOK_EVERY)));
    }
    assert_eq!(test.frames(), 0);
}

#[test]
fn a_tap_presses_and_only_the_first_finger_counts() {
    let mut seen = Seen::new("open");
    let at = seen.place(texts::OPEN_FILES).center();
    assert_eq!(seen.frame(&[(DOWN, at)]).action, None);
    let action = seen.frame(&[(UP, at)]).action;
    assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");
    // Down and up before the next frame.
    let action = seen.frame(&[(DOWN, at), (UP, at)]).action;
    assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");
    // Lifted while a second finger is down.
    let other = pos2(1.0, 1.0);
    seen.frame(&[(DOWN, at)]);
    assert_eq!(seen.finger.event(SECOND_DOWN, 1, other), []);
    let action = seen.frame(&[(SECOND_UP, at)]).action;
    assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");

    let mut finger = Finger::default();
    assert!(!finger.event(DOWN, 0, at).is_empty());
    for action in [SECOND_DOWN, MOVE, SECOND_UP] {
        assert_eq!(finger.event(action, 1, other), [], "{action}");
    }
    assert!(!finger.event(SECOND_UP, 0, at).is_empty(), "ours is lifted");
    assert_eq!(finger.event(MOVE, 0, other), []);
    assert_eq!(finger.event(UP, 1, other), []);
}

#[test]
fn a_cancelled_touch_presses_nothing_and_the_next_one_does() {
    let mut seen = Seen::new("open");
    let button = seen.place(texts::OPEN_FILES);
    let at = button.center();
    for actions in [
        vec![(DOWN, at), (CANCEL, at)],
        // Also where Android tells no place, and if the finger was lifted at none.
        vec![(DOWN, at), (CANCEL, pos2(f32::NAN, 0.0))],
        vec![(DOWN, at), (UP, pos2(f32::NAN, f32::INFINITY))],
    ] {
        for (action, at) in actions {
            assert_eq!(seen.frame(&[(action, at)]).action, None);
        }
        for _ in 0..5 {
            assert_eq!(seen.frame(&[]).action, None);
        }
    }
    assert_eq!(seen.frame(&[(DOWN, at), (CANCEL, at)]).action, None);
    assert_eq!(seen.place(texts::OPEN_FILES), button, "nothing moved");
    // A finger that Android forgot to lift.
    seen.frame(&[(DOWN, at)]);
    assert_eq!(seen.frame(&[(DOWN, at)]).action, None);
    assert!(seen.frame(&[(UP, at)]).action.is_some());
}

#[test]
fn a_finger_never_lifted_does_not_take_the_next_tap() {
    let mut seen = Seen::new("damage-found");
    let lost = seen.place(texts::SHOW_LIST).center();
    let at = seen.place(texts::OPEN_FILES).center();
    assert_eq!(seen.frame(&[(DOWN, lost)]).action, None);
    assert_eq!(seen.frame(&[(DOWN, at)]).action, None);
    let action = seen.frame(&[(UP, at)]).action;
    assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");
}

#[test]
fn a_button_looks_touched_only_while_a_finger_is_on_it() {
    let mut seen = Seen::new("open");
    let at = seen.place(texts::OPEN_FILES).center();
    seen.touch_screen();
    let at_rest = seen.picture();
    for off in [UP, SECOND_UP, CANCEL] {
        seen.frame(&[(DOWN, at)]);
        seen.frame(&[(off, at)]);
        assert!(seen.picture() == at_rest, "after the action {off}");
    }
    seen.frame(&[(DOWN, at)]);
    assert!(seen.picture() != at_rest, "while it is held");
}

#[test]
fn what_makes_no_sense_is_no_touch() {
    let mut finger = Finger::default();
    let at = pos2(5.0, 5.0);
    for (action, pointer, at) in [
        (UP, 0, at),
        (MOVE, 0, at),
        (CANCEL, 0, at),
        (DOWN, -1, at),
        (DOWN, 0, pos2(f32::NAN, 5.0)),
        (DOWN, 0, pos2(5.0, f32::NEG_INFINITY)),
        (7, 0, at),
        (i32::MIN, i32::MAX, at),
    ] {
        assert_eq!(finger.event(action, pointer, at), [], "{action} {pointer}");
        assert_eq!(finger, Finger::default(), "{action} {pointer}");
    }
}

#[test]
fn a_slow_tap_and_one_that_moves_a_little_press() {
    // Also where a finger that moves scrolls.
    for shown in [Seen::new("open").shown, samples::many()] {
        let mut seen = Seen::of(shown);
        let at = seen.place(texts::OPEN_FILES).center();
        seen.touch_screen();
        assert_eq!(seen.frame(&[(DOWN, at)]).action, None);
        // Two seconds.
        for _ in 0..40 {
            assert_eq!(seen.frame(&[]).action, None);
        }
        let action = seen.frame(&[(UP, at)]).action;
        assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");

        let at = seen.place(texts::OPEN_FILES).center();
        // Seven points.
        let end = at + vec2(3.0, -6.3);
        seen.frame(&[(DOWN, at)]);
        assert_eq!(seen.frame(&[(MOVE, at + vec2(1.0, -3.0))]).action, None);
        assert_eq!(seen.frame(&[(MOVE, end)]).action, None);
        let action = seen.frame(&[(UP, end)]).action;
        assert!(matches!(action, Some(Action::OpenFiles(_))), "{action:?}");
    }
}

#[test]
fn a_finger_that_moves_scrolls_and_presses_nothing() {
    let mut seen = Seen::of(samples::many());
    let before = seen.place(texts::OPEN_FILES);
    let mut at = before.center();
    seen.touch_screen();
    seen.frame(&[(DOWN, at)]);
    for _ in 0..10 {
        at.y -= 20.0;
        assert_eq!(seen.frame(&[(MOVE, at)]).action, None);
    }
    assert_eq!(seen.frame(&[(UP, at)]).action, None);
    let after = seen.place(texts::OPEN_FILES);
    assert!(
        after.top() < before.top() - 100.0,
        "{before:?} to {after:?}"
    );
}

#[test]
fn a_screen_at_rest_is_drawn_again_only_for_news() {
    let mut test = Test::new();
    assert_eq!(test.due(), Next::Draw, "the first frame");
    assert_eq!(test.settle(), Next::Ask(LOOK_EVERY));
    let frames = test.frames();
    for _ in 0..100 {
        test.now += 0.5;
        assert_eq!(test.due(), Next::Ask(LOOK_EVERY));
    }
    assert_eq!(test.frames(), frames);
    test.snapshot = open_disk();
    assert_eq!(test.due(), Next::Draw);
    test.settle();
    assert_eq!(test.due(), Next::Ask(LOOK_EVERY));
}

#[test]
fn a_frame_that_egui_wants_later_comes() {
    let mut test = Test::new();
    test.settle();
    let canvas = test.view.canvas.as_mut().expect("created");
    canvas.again = test.now + 0.75;
    let Next::Ask(first) = test.due() else {
        panic!("too early");
    };
    assert_eq!(first, LOOK_EVERY);
    test.now += 0.5;
    let Next::Ask(left) = test.due() else {
        panic!("too early");
    };
    assert!(left > Duration::from_millis(240) && left <= Duration::from_millis(251));
    test.now += 0.26;
    assert_eq!(test.due(), Next::Draw);
    // A finger that rests on a button: egui looks after a while whether it is held.
    test.settle();
    let at = pos2(100.0, 400.0);
    test.touch(DOWN, at);
    test.settle();
    let canvas = test.view.canvas.as_ref().expect("created");
    let left = canvas.again - test.now;
    assert!(left > 0.0 && left < 60.0, "{left}");
}

#[test]
fn java_gets_milliseconds() {
    for (next, is) in [
        (Next::Draw, 0),
        (Next::Text, -1),
        (Next::Ask(LOOK_EVERY), 500),
        (Next::Ask(Duration::ZERO), 1),
        (Next::Ask(Duration::from_micros(1001)), 2),
        (Next::Ask(Duration::MAX), i64::MAX),
    ] {
        assert_eq!(next.to_java(), is, "{next:?}");
    }
}

#[test]
fn a_new_context_gets_all_letters_and_the_screen_goes_on() {
    let mut test = Test::new();
    test.settle();
    assert!(test.letters() > 0);
    let gear = Seen::new("no-disk").place(texts::SETTINGS).center();
    test.tap(gear);
    test.touch(DOWN, gear);
    let told = Arc::new(Told::default());
    test.view
        .created(Box::new(Fake(Arc::clone(&told))), FONT.to_vec());
    test.told = told;
    assert_eq!(test.due(), Next::Draw);
    test.draw().expect("drawn");
    assert_eq!(test.letters(), 1, "in the first frame");
    let canvas = test.view.canvas.as_ref().expect("created");
    assert!(canvas.ctx.input(|i| i.has_touch_screen()), "a drag scrolls");
    test.settle();
    assert!(test.view.screen.back(), "the settings are still open");
    assert!(!test.view.screen.back());
}

#[test]
fn a_touch_that_came_before_the_new_context_is_not_lost() {
    let mut test = Test::new();
    test.snapshot = open_disk();
    test.settle();
    let at = files_button(&mut test);
    // Down, or down and up, when the surface is made anew.
    for up_before in [false, true] {
        test.touch(DOWN, at);
        if up_before {
            test.touch(UP, at);
        }
        test.view
            .created(Box::new(Fake(Arc::clone(&test.told))), FONT.to_vec());
        assert_eq!(test.draw(), Ok(Next::Draw), "the touch waits");
        test.draw().expect("drawn");
        if !up_before {
            test.touch(UP, at);
        }
        test.settle();
        assert!(test.view.waiting.take().is_some(), "{up_before}");
    }
    // One that the lost context saw begin presses nothing, and the next one does.
    test.touch(DOWN, at);
    test.draw().expect("drawn");
    test.view
        .created(Box::new(Fake(Arc::clone(&test.told))), FONT.to_vec());
    test.touch(UP, at);
    test.settle();
    assert_eq!(test.view.waiting.take(), None);
    test.tap(at);
    assert!(test.view.waiting.take().is_some());
}

#[test]
fn a_new_context_keeps_the_place_of_what_scrolls() {
    let disk = |i: i32| Disk {
        root_id: format!("id{i}"),
        ..open_disk().disks.remove(0)
    };
    let mut test = Test::new();
    test.snapshot.disks = (10..40).map(disk).collect();
    let mut top = Test::new();
    top.snapshot = test.snapshot.clone();
    top.settle();
    test.settle();
    let mut finger = pos2(180.0, 700.0);
    test.touch(DOWN, finger);
    for _ in 0..20 {
        test.draw().expect("drawn");
        finger.y -= 25.0;
        test.touch(MOVE, finger);
    }
    test.draw().expect("drawn");
    test.touch(UP, finger);
    test.settle();
    // Which disk a tap at the same place opens.
    let at = files_button(&mut test);
    let opened = |test: &mut Test| {
        test.tap(at);
        test.view.waiting.take().map(|[_, _, root]| root)
    };
    let root = opened(&mut test);
    assert!(root.is_some());
    assert_ne!(opened(&mut top), root, "it scrolled");
    test.view
        .created(Box::new(Fake(Arc::clone(&test.told))), FONT.to_vec());
    test.settle();
    assert_eq!(opened(&mut test), root);
}

#[test]
fn another_thread_draws_nothing() {
    let mut test = Test::new();
    test.settle();
    let frames = test.frames();
    test.snapshot = open_disk();
    std::thread::scope(|scope| {
        let old = scope.spawn(|| {
            assert_eq!(test.due(), Next::Ask(LOOK_EVERY));
            assert_eq!(test.draw(), Ok(Next::Ask(LOOK_EVERY)));
        });
        old.join().expect("an earlier view's thread");
    });
    assert_eq!(test.frames(), frames);
    assert_eq!(test.due(), Next::Draw);
}

#[test]
fn a_frame_that_failed_is_drawn_again_with_all_letters_and_three_are_the_end() {
    let mut test = Test::new();
    test.settle();
    test.told.fail.store(BAD_FRAMES - 1, Ordering::SeqCst);
    for _ in 1..BAD_FRAMES {
        assert_eq!(test.draw(), Ok(Next::Draw));
    }
    let letters = test.letters();
    test.draw().expect("drawn");
    assert_eq!(test.letters(), letters + 1);
    let canvas = test.view.canvas.as_ref().expect("created");
    assert!(canvas.ctx.input(|i| i.has_touch_screen()), "a drag scrolls");
    test.settle();
    test.told.fail.store(BAD_FRAMES, Ordering::SeqCst);
    for _ in 1..BAD_FRAMES {
        assert_eq!(test.draw(), Ok(Next::Draw));
    }
    assert_eq!(test.draw(), Err("no more memory".into()));
}

#[test]
fn a_pressed_button_is_told_to_java_once() {
    let mut test = Test::new();
    test.snapshot = open_disk();
    test.settle();
    // Where it is depends on the texts above it: a tap at each place.
    for y in 1..20 {
        test.view.screen.back();
        test.tap(pos2(180.0, 37.0 * y as f32));
    }
    let files = [
        "files".to_string(),
        "Open the Files app and choose Backup in its side menu.".into(),
        "id".into(),
    ];
    assert_eq!(test.view.waiting.take(), Some(files));
    test.settle();
    assert_eq!(test.view.waiting, None, "once");
}

#[test]
fn the_question_for_notifications_is_counted_when_java_fetches_it() {
    let asked = || api::snapshot().settings.notices_asked;
    let mut test = Test::new();
    test.view.waiting = Some(["files".into(), String::new(), "id".into()]);
    let ui = ui_of(test.view);
    assert!(ui.action().is_some());
    assert_eq!(asked(), Asked::No, "another action");
    let mut test = Test::new();
    test.view.waiting = Some([PERMISSION.into(), String::new(), NOTIFICATIONS.into()]);
    let ui = ui_of(test.view);
    assert_eq!(asked(), Asked::No, "not fetched yet");
    assert!(ui.action().is_some());
    assert_eq!(asked(), Asked::Once);
}

#[test]
fn java_fetches_an_action_once() {
    let mut test = Test::new();
    test.snapshot = open_disk();
    test.settle();
    let at = files_button(&mut test);
    test.tap(at);
    let ui = ui_of(test.view);
    assert!(ui.action().is_some_and(|asked| asked[0] == "files"));
    assert_eq!(ui.action(), None, "it would open the file browser again");
}

#[test]
fn java_gets_what_it_needs_for_each_action() {
    use abfs_ui::Form;
    let mut snapshot = open_disk();
    snapshot.disks[0].title = "a\u{202e}b".into();
    let open = |root: &str| for_java(Action::OpenFiles(root.into()), &snapshot).expect("for Java");
    let otherwise = texts::open_yourself("a\u{fffd}b");
    assert_eq!(open("id")[1], otherwise, "no control character");
    let rescue = texts::open_yourself("Rescue: a\u{fffd}b");
    assert_eq!(open("id:zeroes"), ["files", &rescue, "id:zeroes"]);
    let gone = texts::open_yourself("other");
    assert_eq!(open("other"), ["files", &gone, "other"]);
    for (form, title) in [
        (Form::Default, "androidbcachefs: report\n"),
        (Form::Full, "androidbcachefs: full report\n"),
    ] {
        let share = for_java(Action::Share(form), &snapshot).expect("for Java");
        assert_eq!(share[..2], ["share", texts::NOT_SHARED]);
        assert!(share[2].starts_with(title), "{}", share[2]);
    }
    let read = for_java(Action::ShareText("a\nb\n".into()), &snapshot);
    assert_eq!(
        read.expect("for Java"),
        ["share", texts::NOT_SHARED, "a\nb\n"]
    );
    for own in [
        Action::Read(Form::Full),
        Action::CloseWarning,
        Action::StartRescue {
            open: 1,
            root: "id:zeroes".into(),
        },
        Action::RescueAll { open: 1, all: true },
        Action::EndRescue(1),
        Action::SetUnverifiedToo(true),
        Action::SetAppearance(abfs_ui::egui::ThemePreference::Dark),
    ] {
        assert_eq!(for_java(own, &snapshot), None);
    }
}

#[test]
fn the_user_is_asked_for_notifications_when_a_disk_is_there_until_there_is_an_answer() {
    let question = ["permission", "", "android.permission.POST_NOTIFICATIONS"];
    let mut test = Test::new();
    test.snapshot = Snapshot::default();
    test.settle();
    assert_eq!(test.view.waiting, None, "no disk");
    // The warning is to be read first.
    test.snapshot.disks = open_disk().disks;
    test.snapshot.refused.unverified = 1;
    test.settle();
    assert_eq!(test.view.waiting, None);
    assert!(test.view.screen.back(), "the warning is open");
    test.settle();
    let asked = test.view.waiting.take().expect("the question");
    assert_eq!(asked, question);
    test.snapshot.disks[0].title = "Other".into();
    test.settle();
    assert_eq!(test.view.waiting, None, "the question may still be open");
    // It was closed without an answer, and the app comes to the screen again.
    test.snapshot.settings.notices_asked = Asked::Once;
    test.view.resumed();
    test.settle();
    assert_eq!(test.view.waiting.as_ref(), Some(&asked));
    test.view.resumed();
    test.view.waiting = None;
    test.settle();
    assert_eq!(test.view.waiting, None, "it was still to come");
    test.snapshot.settings.notices_asked = Asked::Done;
    test.view.resumed();
    test.settle();
    assert_eq!(test.view.waiting, None, "answered, or asked twice");

    let mut later = Test::new();
    later.snapshot = open_disk();
    later.settle();
    assert_eq!(later.view.waiting, None, "asked before the app started");
}

#[test]
fn a_file_refused_while_the_screen_rests_brings_the_warning() {
    let mut test = Test::new();
    test.settle();
    test.snapshot.refused.unverified = 1;
    assert_eq!(test.due(), Next::Draw);
    test.settle();
    assert!(test.view.screen.back(), "the warning is open");
    test.settle();
    assert!(!test.view.screen.back(), "and comes once");
}

/// Where the warning has the button that allows such files.
fn open_anyway() -> Pos2 {
    let mut seen = Seen::new("no-disk");
    seen.screens.warn(abfs_ui::Warning::Unverified);
    seen.place(texts::OPEN_ANYWAY).center()
}

/// Whether a warning is open.
fn is_warned(test: &Test) -> bool {
    test.view.screen.warned_since().is_some()
}

#[test]
fn a_tap_right_after_the_warning_came_does_not_answer_it() {
    let at = open_anyway();
    // Drawn on, on a new context, or on one whose first frame fails.
    for (new_context, fails) in [(false, 0), (true, 0), (true, 1)] {
        let mut test = Test::new();
        test.settle();
        test.snapshot.refused.unverified = 1;
        if new_context {
            test.view
                .created(Box::new(Fake(Arc::clone(&test.told))), FONT.to_vec());
            test.told.fail.store(fails, Ordering::SeqCst);
        }
        // Made before the warning is on the screen.
        test.touch(DOWN, at);
        test.touch(UP, at);
        test.touch(DOWN, at);
        test.draw().expect("drawn");
        test.settle();
        test.touch(UP, at);
        test.settle();
        assert!(is_warned(&test), "{new_context} {fails}");
        assert!(test.view.events.is_empty());
        // Too early.
        test.tap(at);
        assert!(is_warned(&test), "{new_context} {fails}");
    }
}

#[test]
fn touches_that_waited_for_a_new_context_do_not_answer_a_warning_that_comes_with_it() {
    let mut seen = Seen::new("no-disk");
    seen.screens.warn(abfs_ui::Warning::Unverified);
    let cancel = seen.place(texts::CANCEL).center();
    let mut test = Test::new();
    test.settle();
    // New, then one that was open for long before the context was lost.
    test.snapshot.refused.unverified = 1;
    for _ in 0..2 {
        test.view
            .created(Box::new(Fake(Arc::clone(&test.told))), FONT.to_vec());
        test.touch(DOWN, cancel);
        test.touch(UP, cancel);
        test.settle();
        assert!(is_warned(&test));
        test.now += 5.0;
        test.settle();
    }
    test.tap(cancel);
    assert!(!is_warned(&test), "a tap on what is seen does");
}

#[test]
fn once_drawing_failed_the_text_is_shown_and_the_engine_goes_on() {
    let ui = Ui::new();
    assert!(!ui.back(), "the first screen");
    assert_eq!(ui.due(), Next::Ask(LOOK_EVERY), "no surface yet");
    assert_eq!(ui.with::<()>(|_| panic!("drawing holiday.jpg")), None);
    // The log that is in every report says where, and no name of a file.
    let log = abfs_android_glue::kept();
    let lines = log.of(abfs_android_glue::Source::App);
    let lines: Vec<String> = lines.map(ToString::to_string).collect();
    let is_told = |l: &String| l.contains("cannot be drawn") && l.contains("view/tests.rs:");
    assert!(lines.iter().any(is_told), "{lines:?}");
    assert!(!lines.iter().any(|l| l.contains("holiday.jpg")));
    for next in [ui.due(), ui.draw(5, 5)] {
        assert_eq!(next, Next::Text);
    }
    ui.resumed();
    ui.window(Window::default());
    ui.touch(DOWN, 0, 1.0, 1.0);
    assert!(!ui.back());
    assert_eq!(ui.action(), None);
    ui.created(|| -> Result<Fake, String> { panic!("never asked for") });
    assert_eq!(ui.draw(5, 5), Next::Text);
    assert_eq!(abfs_android_glue::poisoned(), None);
    assert_eq!(abfs_android_glue::run(|| 1), Ok(1), "the engine");

    // Without a font of the device, as on this computer, or without OpenGL.
    let ui = Ui::new();
    ui.created(|| Err::<Fake, _>("no OpenGL".into()));
    assert_eq!(ui.due(), Next::Text);
}

#[test]
fn the_smoke_script_is_told_where_to_tap() {
    let mut test = Test::new();
    test.view.window = Window::new(DENSITY, 1.25, true, [0, 40, 0, 80]);
    test.snapshot = open_disk();
    test.settle();
    let first = test.view.watch.screen.clone();
    let state = "ui-smoke: screen size=720x1480 area=0,40,720,1400 density=2.00 text=1.25 night=1 dark=1 \
        unverified=off opening=0 failed=0 stopped=0 disks=id:open:NoDamageRecorded | ";
    assert!(first.starts_with(state), "{first}");
    assert!(!first.contains("Backup"), "{first}");
    let names = |line: &str| -> Vec<String> {
        let controls = line.split(" | ").skip(1);
        let names = controls.map(|c| c.split(" @").next().expect("a name").to_string());
        names.collect()
    };
    assert_eq!(names(&first), [texts::SETTINGS, texts::OPEN_FILES]);
    // The middle of a control, as the script finds it.
    let middle = |line: &str, name: &str| {
        let mut controls = line.split(" | ").skip(1);
        let place = controls.find_map(|c| c.strip_prefix(name)?.strip_prefix(" @"));
        let place = place.unwrap_or_else(|| panic!("no {name} in {line}"));
        let sides = place.split(' ').next().expect("a place").split(',');
        let sides: Vec<f32> = sides.map(|side| side.parse().expect("a number")).collect();
        let [left, top, right, bottom] = sides[..] else {
            panic!("{place}");
        };
        assert!(left >= 0.0 && right <= 720.0 && top >= 40.0, "{place}");
        // In points, as `Test::tap` takes it.
        pos2(left + right, top + bottom) / (2.0 * DENSITY)
    };
    test.tap(middle(&first, texts::OPEN_FILES));
    assert_eq!(test.view.waiting.take().expect("for Java")[0], "files");
    test.tap(middle(&first, texts::SETTINGS));
    let settings = test.view.watch.screen.clone();
    assert_eq!(names(&settings)[..2], [texts::BACK, texts::UNVERIFIED_TOO]);
    let option = settings.split(" | ").nth(2).expect("the option");
    assert!(option.ends_with(" off"), "{option}");
    assert!(names(&settings).contains(&texts::SHARE.to_string()));
    // The warning's button is not to be pressed at first.
    test.snapshot.refused.unverified = 1;
    test.draw().expect("drawn");
    test.draw().expect("drawn");
    let warning = test.view.watch.screen.clone();
    assert_eq!(names(&warning), [texts::OPEN_ANYWAY, texts::CANCEL]);
    let anyway = |line: &str| line.split(" | ").nth(1).map(|c| c.ends_with(" disabled"));
    assert_eq!(anyway(&warning), Some(true), "{warning}");
    test.now += 2.0;
    test.settle();
    let later = test.view.watch.screen.clone();
    assert_eq!(anyway(&later), Some(false), "{later}");
}

#[test]
fn the_smoke_script_is_told_of_every_frame_and_of_a_screen_once() {
    let mut watch = watch::Watch::default();
    let ms = Duration::from_millis;
    assert_eq!(
        watch.drawn("a".into(), 0.5, ms(20), false),
        [
            "ui-smoke: frames=1 new=1 ms=20.0 longest=20.0 at=0.520",
            "a"
        ]
    );
    assert!(watch.drawn("a".into(), 0.6, ms(4), false).is_empty());
    assert_eq!(watch.drawn("b".into(), 0.7, ms(6), false), ["b"]);
    assert_eq!(
        watch.drawn("b".into(), 0.8, ms(2), true),
        ["ui-smoke: frames=4 new=3 ms=12.0 longest=6.0 at=0.802"]
    );
    // One that never rests is told of too.
    let lines = (0..120).flat_map(|_| watch.drawn("b".into(), 1.0, ms(1), false));
    assert_eq!(lines.count(), 2);
}
