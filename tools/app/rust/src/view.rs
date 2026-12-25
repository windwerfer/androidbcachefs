// SPDX-License-Identifier: GPL-2.0-only
//! The screens on Android's surface (plan-goal6 S5): what `UiView.java` calls, frame by frame, on its
//! render thread (jni-boundary.md, *The calls* and *Threading*). A frame is made of the newest snapshot
//! and waits for no engine call. The app's one [`Ui`] outlives every Activity, surface and OpenGL context. If drawing
//! fails or panics it is over until the process ends: Java shows the plain text instead, and the
//! engine goes on.

mod font;
pub mod gl;
mod input;
#[cfg(test)]
mod tests;
#[cfg(any(test, feature = "debug-image"))]
mod watch;

use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, PoisonError};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use abfs_android_glue::{Priority, caught_apart, log, one_line};
use abfs_ui::egui::{
    ClippedPrimitive, Context, Event, FullOutput, RawInput, TexturesDelta, Theme, ViewportId,
    ViewportInfo,
};
use abfs_ui::{Action, look, texts};

use crate::api;
use crate::losses::Part;
use crate::rescue::Choice;
use crate::screen::Screen;
use crate::settings::Asked;
use crate::state::{Disk, Snapshot};
use input::Finger;
pub use input::Window;

/// How often a screen at rest is asked whether the app has news for it, as Rust does not call Java.
const LOOK_EVERY: Duration = Duration::from_millis(500);
/// So many frames in a row with an error end the drawing.
const BAD_FRAMES: u32 = 3;

/// What puts a frame on the surface.
pub trait Paint: Send {
    /// The longest side of a picture it takes, in pixels.
    fn max_texture_side(&self) -> usize;

    /// @primitives on a surface of @size pixels, @scale of them in a point, after @textures were
    /// taken over.
    fn paint(
        &mut self,
        size: [u32; 2],
        scale: f32,
        primitives: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
    ) -> Result<(), String>;
}

/// What Java does next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// Draws a frame.
    Draw,
    /// Asks again after this time.
    Ask(Duration),
    /// Shows the plain text for good.
    Text,
}

impl Next {
    /// As Java gets it: milliseconds, 0 to draw now, less than 0 for the text.
    pub fn to_java(self) -> i64 {
        match self {
            Next::Draw => 0,
            Next::Text => -1,
            // Rounded up, or the frame would come too early and find nothing to do.
            Next::Ask(after) => i64::try_from(after.as_micros().div_ceil(1000))
                .unwrap_or(i64::MAX)
                .max(1),
        }
    }
}

/// The screens and, once there is one, the OpenGL context they are drawn with.
struct View {
    screen: Screen,
    window: Window,
    finger: Finger,
    /// Not given to egui yet.
    events: Vec<Event>,
    started: Instant,
    canvas: Option<Canvas>,
    /// What Java has to do for the user, not fetched yet.
    waiting: Option<[String; 3]>,
    /// The user was asked for notifications since the app came to the screen: the question may still be open.
    asked: bool,
    #[cfg(any(test, feature = "debug-image"))]
    watch: watch::Watch,
}

/// What belongs to one OpenGL context.
struct Canvas {
    ctx: Context,
    /// Whether nothing was drawn with @ctx yet.
    fresh: bool,
    font: Vec<u8>,
    painter: Box<dyn Paint>,
    /// The render thread, whose context it is: an earlier view may draw once more on its own.
    thread: ThreadId,
    /// What the last frame showed.
    shown: Option<Snapshot>,
    /// When egui wants the next frame, on the clock of [`View::now`].
    again: f64,
    /// How many frames in a row had an error.
    bad: u32,
}

impl Default for View {
    fn default() -> View {
        View {
            screen: Screen::default(),
            window: Window::default(),
            finger: Finger::default(),
            events: Vec::new(),
            started: Instant::now(),
            canvas: None,
            waiting: None,
            asked: false,
            #[cfg(any(test, feature = "debug-image"))]
            watch: watch::Watch::default(),
        }
    }
}

/// A context for @font. egui sends the letters it drew only once, so a new OpenGL context needs one;
/// it goes on where @before was, with the place of what scrolls.
fn context(font: &[u8], before: Option<&Context>) -> Context {
    let ctx = Context::default();
    if let Some(before) = before {
        let memory = before.memory(|memory| memory.clone());
        ctx.memory_mut(|m| *m = memory);
    }
    look::set_font(&ctx, font.to_vec());
    // By it egui tells where the controls are.
    #[cfg(any(test, feature = "debug-image"))]
    ctx.enable_accesskit();
    ctx
}

impl View {
    /// The app was started, or came back to the screen.
    fn resumed(&mut self) {
        self.screen.resumed();
        // A question that Java has not taken yet is still to come.
        self.asked = self.waiting.is_some();
    }

    /// In seconds, only ever forwards.
    fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    /// Everything of the OpenGL context before is gone; @painter is for the new one, which belongs
    /// to this thread. A touch that no frame has seen yet stays, unless a warning comes first.
    fn created(&mut self, painter: Box<dyn Paint>, font: Vec<u8>) {
        self.screen.not_seen();
        let ctx = context(&font, self.canvas.as_ref().map(|canvas| &canvas.ctx));
        self.canvas = Some(Canvas {
            ctx,
            fresh: true,
            font,
            painter,
            thread: thread::current().id(),
            shown: None,
            again: 0.0,
            bad: 0,
        });
    }

    fn touch(&mut self, action: i32, pointer: i32, x: f32, y: f32) {
        let at = self.window.point(x, y);
        self.events.extend(self.finger.event(action, pointer, at));
    }

    /// A frame of @snapshot at the time @now on a surface of @size pixels; @losses as
    /// [`Screen::frame`] has it. Err: there will be no other.
    fn draw(
        &mut self,
        now: f64,
        size: [i32; 2],
        snapshot: Snapshot,
        losses: impl FnOnce(u64, usize, usize) -> Option<Part>,
    ) -> Result<Next, String> {
        let here = thread::current().id();
        let canvas = self.canvas.as_mut().filter(|canvas| canvas.thread == here);
        let (Some(canvas), Some(size)) = (canvas, input::pixels(size)) else {
            return Ok(Next::Ask(LOOK_EVERY));
        };
        #[cfg(any(test, feature = "debug-image"))]
        let begun = Instant::now();
        // egui finds what is touched by the frame before: a new context gets the touches with its second.
        let events = if std::mem::take(&mut canvas.fresh) {
            vec![input::touch_screen()]
        } else {
            std::mem::take(&mut self.events)
        };
        let mut input = RawInput {
            // egui draws on all of it: what is left out is what the system's bars cover.
            screen_rect: Some(self.window.area(size)),
            max_texture_side: Some(canvas.painter.max_texture_side()),
            time: Some(now),
            system_theme: Some(if self.window.night {
                Theme::Dark
            } else {
                Theme::Light
            }),
            focused: true,
            events,
            ..RawInput::default()
        };
        let root = ViewportInfo {
            native_pixels_per_point: Some(self.window.density),
            ..ViewportInfo::default()
        };
        input.viewports.insert(ViewportId::ROOT, root);
        let text_scale = self.window.text_scale;
        let warned = self.screen.warned_since();
        let (output, action) = self
            .screen
            .frame(&canvas.ctx, input, text_scale, &snapshot, losses);
        if let Some(action) = action.and_then(|action| for_java(action, &snapshot)) {
            self.waiting = Some(action);
        }
        let warned_now = self.screen.warned_since();
        if warned_now.is_some() && warned_now != warned {
            // A warning takes the place of what the finger was meant for.
            self.events = self.finger.cancel();
        }
        if self.waiting.is_none() && warned_now.is_none() && !self.asked && asks(&snapshot) {
            self.asked = true;
            self.waiting = Some([PERMISSION.into(), String::new(), NOTIFICATIONS.into()]);
        }
        #[cfg(any(test, feature = "debug-image"))]
        let told = watch::screen(&canvas.ctx, &self.window, size, &snapshot, &output);
        canvas.shown = Some(snapshot);
        canvas.paint(now, size, output)?;
        if canvas.fresh {
            // It could not be painted.
            self.screen.not_seen();
        }
        #[cfg(any(test, feature = "debug-image"))]
        if !canvas.fresh {
            let rests = self.events.is_empty() && canvas.next(now) != Next::Draw;
            for line in self.watch.drawn(told, now, begun.elapsed(), rests) {
                abfs_android_glue::to_logcat(Priority::Info, &line);
            }
        }
        if !self.events.is_empty() {
            return Ok(Next::Draw);
        }
        Ok(canvas.next(now))
    }

    /// Whether a frame is due at the time @now, with @snapshot being what the app knows.
    fn due(&self, now: f64, snapshot: &Snapshot) -> Next {
        let here = thread::current().id();
        match &self.canvas {
            Some(canvas) if canvas.thread != here => Next::Ask(LOOK_EVERY),
            Some(canvas) if canvas.shown.as_ref() != Some(snapshot) => Next::Draw,
            Some(canvas) => canvas.next(now),
            None => Next::Ask(LOOK_EVERY),
        }
    }
}

impl Canvas {
    /// @output of a frame at the time @now on the surface. Err once too many frames failed.
    fn paint(&mut self, now: f64, size: [u32; 2], mut output: FullOutput) -> Result<(), String> {
        let root = output.viewport_output.get(&ViewportId::ROOT);
        let delay = root.map_or(Duration::MAX, |root| root.repaint_delay);
        self.again = now + delay.as_secs_f64();
        let shapes = std::mem::take(&mut output.shapes);
        let primitives = self.ctx.tessellate(shapes, output.pixels_per_point);
        let textures = &mut output.textures_delta;
        let painted = self
            .painter
            .paint(size, output.pixels_per_point, &primitives, textures);
        // egui wants it empty before it is dropped, also what a painter that failed left in it.
        textures.clear();
        let Err(why) = painted else {
            self.bad = 0;
            return Ok(());
        };
        self.bad += 1;
        if self.bad >= BAD_FRAMES {
            return Err(why);
        }
        log(
            Priority::Warn,
            &format!("a frame of the screen: {why}; drawn again"),
        );
        // It may be letters that did not arrive: all of them are sent again.
        self.ctx = context(&self.font, Some(&self.ctx));
        self.fresh = true;
        self.again = now;
        Ok(())
    }

    fn next(&self, now: f64) -> Next {
        let left = self.again - now;
        if left <= 0.0 {
            return Next::Draw;
        }
        let left = Duration::try_from_secs_f64(left).unwrap_or(LOOK_EVERY);
        Next::Ask(left.min(LOOK_EVERY))
    }
}

/// The kind of [`Ui::action`] for which Java asks the user for a permission, and the one that Android wants for
/// notifications from version 13 on.
const PERMISSION: &str = "permission";
const NOTIFICATIONS: &str = "android.permission.POST_NOTIFICATIONS";

/// Whether to ask for notifications, when there is a disk that one would be about: not again after an answer,
/// and twice at most without one.
fn asks(snapshot: &Snapshot) -> bool {
    let has_disk = snapshot.disks.iter().any(Disk::is_reached);
    has_disk && snapshot.stopped.is_none() && snapshot.settings.notices_asked != Asked::Done
}

/// What Java does for @action, asked for on a screen of @snapshot: its kind, what to tell the user if no
/// app takes it, and what it is about. None if the app itself did it. The kinds are
/// - `files`: the root with this id opened in the system's file browser;
/// - `share`: this text given to an app of the user's choice.
fn for_java(action: Action, snapshot: &Snapshot) -> Option<[String; 3]> {
    match action {
        Action::OpenFiles(root) => {
            let name = snapshot.disks.iter().find_map(|disk| {
                let title = one_line(&disk.title);
                if disk.root_id == root {
                    return Some(title);
                }
                let is_rescue = Choice::default().root_id(&disk.root_id) == root;
                is_rescue.then(|| texts::rescue_of(&title))
            });
            let name = name.unwrap_or_else(|| root.clone());
            Some(["files".into(), texts::open_yourself(&name), root])
        }
        Action::Share(form) => {
            let report = api::report_to_share(form.into());
            Some(["share".into(), texts::NOT_SHARED.into(), report])
        }
        Action::ShareText(report) => {
            Some(["share".into(), texts::NOT_SHARED.into(), report.to_string()])
        }
        Action::Read(_)
        | Action::SetUnverifiedToo(_)
        | Action::SetAppearance(_)
        | Action::StartRescue { .. }
        | Action::RescueAll { .. }
        | Action::EndRescue(_)
        | Action::CloseWarning => None,
    }
}

enum State {
    NotYet,
    Drawing(Box<View>),
    /// Drawing failed: never again in this process.
    Over,
}

/// The app's screen, for any thread; a call waits at most for a frame of another view.
pub struct Ui(Mutex<State>);

/// The one of the app.
pub static UI: Ui = Ui::new();

impl Ui {
    const fn new() -> Ui {
        Ui(Mutex::new(State::NotYet))
    }

    /// @f on the view; None if drawing is over, and it is once @f fails or panics.
    fn with<T>(&self, f: impl FnOnce(&mut View) -> Result<T, String>) -> Option<T> {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let done = caught_apart(AssertUnwindSafe(|| {
            if matches!(*state, State::NotYet) {
                *state = State::Drawing(Box::default());
            }
            match &mut *state {
                State::Drawing(view) => f(view).map(Some),
                State::NotYet | State::Over => Ok(None),
            }
        }));
        // The text of a panic can hold what is on the screen, names of files too: `caught_apart` puts it
        // where it may be, and this line has where it was.
        let done = done.unwrap_or_else(|panic| Err(panic.unnamed()));
        done.unwrap_or_else(|why| {
            *state = State::Over;
            let line = format!("the screen cannot be drawn, plain text from now on: {why}");
            log(Priority::Error, &line);
            None
        })
    }

    /// A new OpenGL context, current on this thread; @painter makes what draws with it.
    pub fn created<P: Paint + 'static>(&self, painter: impl FnOnce() -> Result<P, String>) {
        self.with(|view| {
            let font = font::load().ok_or("no font was found on this device")?;
            view.created(Box::new(painter()?), font);
            Ok(())
        });
    }

    /// The app was started, or came back to the screen; before the first frame after it.
    pub fn resumed(&self) {
        self.with(|view| {
            view.resumed();
            Ok(())
        });
    }

    /// What Android says of the window, for the frames from now on.
    pub fn window(&self, window: Window) {
        self.with(|view| {
            view.window = window;
            Ok(())
        });
    }

    /// A `MotionEvent`'s masked action, of the pointer with the id @pointer, at @x and @y in pixels.
    pub fn touch(&self, action: i32, pointer: i32, x: f32, y: f32) {
        self.with(|view| {
            view.touch(action, pointer, x, y);
            Ok(())
        });
    }

    /// The system's Back; false if the first screen is shown, so that it leaves the app.
    pub fn back(&self) -> bool {
        self.with(|view| Ok(view.screen.back())).unwrap_or(false)
    }

    /// A frame on a surface of @width times @height pixels.
    pub fn draw(&self, width: i32, height: i32) -> Next {
        self.with(|view| {
            let now = view.now();
            view.draw(now, [width, height], api::snapshot(), api::losses_part)
        })
        .unwrap_or(Next::Text)
    }

    /// Whether a frame is due, asked while nothing is drawn.
    pub fn due(&self) -> Next {
        self.with(|view| Ok(view.due(view.now(), &api::snapshot())))
            .unwrap_or(Next::Text)
    }

    /// What Java has to do for the user, once ([`for_java`]), or the question for notifications ([`asks`]).
    pub fn action(&self) -> Option<[String; 3]> {
        let action = self.with(|view| Ok(view.waiting.take())).flatten();
        if action.as_ref().is_some_and(|[kind, ..]| kind == PERMISSION) {
            api::notices_asked();
        }
        action
    }
}
