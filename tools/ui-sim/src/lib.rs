// SPDX-License-Identifier: GPL-2.0-only
//! Test equipment for the screens of tools/ui: a [`Device`] draws frames without a graphics chip,
//! tells what text and which controls are where, and presses them with egui's own input. Never
//! linked into the app.

mod picture;
pub mod samples;

use std::collections::HashMap;

use abfs_ui::egui::accesskit::{Role, Toggled};
use abfs_ui::egui::epaint::ClippedShape;
use abfs_ui::egui::{
    Context, Event, FullOutput, ImageData, Modifiers, MouseWheelSource, MouseWheelUnit,
    PointerButton, Pos2, RawInput, Rect, Shape, TextureId, Theme, TouchPhase, Vec2, ViewportId,
    ViewportInfo, pos2, vec2,
};
use abfs_ui::{Action, look, texts};

pub use picture::Picture;

/// The time between two frames, in seconds.
const FRAME: f64 = 0.05;
/// The most frames that a search for a control on a screen that scrolls takes.
const FRAMES_MAX: usize = 2000;

/// What draws a frame and answers what was asked for with it.
pub type Draw<'a> = dyn FnMut(&Context, RawInput) -> (FullOutput, Option<Action>) + 'a;

/// The finger put down at @at, or taken off there.
pub fn finger(at: Pos2, down: bool) -> Event {
    Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed: down,
        modifiers: Modifiers::NONE,
    }
}

/// A device with a screen, on which something draws.
pub struct Device {
    pub ctx: Context,
    /// Of the screen, in points.
    size: Vec2,
    /// Pixels in a point.
    density: f32,
    theme: Theme,
    time: f64,
    textures: HashMap<TextureId, picture::Texture>,
}

/// What can be pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub role: Role,
    pub name: String,
    pub rect: Rect,
    /// Of what can be on or off.
    pub on: Option<bool>,
}

/// A text as it was painted.
#[derive(Debug, Clone, PartialEq)]
pub struct Painted {
    pub text: String,
    pub rect: Rect,
    /// Where on the screen it is shown.
    pub clip: Rect,
    /// Whether an end of it was left out.
    pub elided: bool,
}

/// One frame.
pub struct Frame {
    pub action: Option<Action>,
    /// From the top of the screen down.
    pub controls: Vec<Control>,
    pub texts: Vec<Painted>,
    shapes: Vec<ClippedShape>,
    density: f32,
}

impl Frame {
    pub fn control(&self, name: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.name == name)
    }

    pub fn has_text(&self, text: &str) -> bool {
        self.texts.iter().any(|t| t.text == text)
    }

    /// All texts, a line each.
    pub fn text(&self) -> String {
        let texts: Vec<&str> = self.texts.iter().map(|t| t.text.as_str()).collect();
        texts.join("\n")
    }
}

impl Device {
    /// One whose only font is the file @font.
    pub fn new(font: &[u8], size: Vec2, density: f32, theme: Theme) -> Device {
        let ctx = Context::default();
        ctx.enable_accesskit();
        look::set_font(&ctx, font.to_vec());
        Device {
            ctx,
            size,
            density,
            theme,
            time: 0.0,
            textures: HashMap::new(),
        }
    }

    /// A frame of what @draw draws, after @events.
    pub fn frame(&mut self, events: Vec<Event>, draw: &mut Draw<'_>) -> Frame {
        self.time += FRAME;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            system_theme: Some(self.theme),
            focused: true,
            events,
            ..RawInput::default()
        };
        let root = ViewportInfo {
            native_pixels_per_point: Some(self.density),
            ..ViewportInfo::default()
        };
        input.viewports.insert(ViewportId::ROOT, root);
        let (mut output, action) = draw(&self.ctx, input);
        for (id, deltas) in output.textures_delta.set.drain() {
            for delta in deltas {
                let ImageData::Color(image) = &delta.image;
                let texture = self.textures.entry(id).or_default();
                texture.apply(image, delta.pos);
            }
        }
        for id in output.textures_delta.free.drain() {
            self.textures.remove(&id);
        }
        let tree = output.platform_output.accesskit_update.take();
        let nodes = tree.map(|tree| tree.nodes).unwrap_or_default();
        let controls = nodes.iter().filter_map(|(_, node)| {
            let role = node.role();
            if !matches!(role, Role::Button | Role::CheckBox | Role::RadioButton) {
                return None;
            }
            let at = node.bounds()?;
            Some(Control {
                role,
                name: node.label().unwrap_or_default().to_string(),
                rect: Rect::from_min_max(
                    pos2(at.x0 as f32, at.y0 as f32),
                    pos2(at.x1 as f32, at.y1 as f32),
                ),
                on: node.toggled().map(|on| on == Toggled::True),
            })
        });
        let mut controls: Vec<Control> = controls.collect();
        // egui gives them in the order of a hash map.
        let place = |c: &Control| (c.rect.top(), c.rect.left());
        controls.sort_by(|a, b| place(a).partial_cmp(&place(b)).expect("a place"));
        let mut texts = Vec::new();
        for shape in &output.shapes {
            painted(&shape.shape, shape.clip_rect, &mut texts);
        }
        Frame {
            action,
            controls,
            texts,
            shapes: std::mem::take(&mut output.shapes),
            density: output.pixels_per_point,
        }
    }

    /// Frames without input until what is drawn stays at its place.
    pub fn settle(&mut self, draw: &mut Draw<'_>) -> Frame {
        let mut last = self.frame(Vec::new(), draw);
        for _ in 0..FRAMES_MAX {
            let next = self.frame(Vec::new(), draw);
            assert_eq!(next.action, None, "an action nobody asked for");
            if next.controls == last.controls && next.texts == last.texts {
                return next;
            }
            last = next;
        }
        panic!("the screen does not come to rest");
    }

    /// Frames without input for @seconds; the last one.
    pub fn wait(&mut self, seconds: f64, draw: &mut Draw<'_>) -> Frame {
        let end = self.time + seconds;
        while self.time < end {
            self.frame(Vec::new(), draw);
        }
        self.settle(draw)
    }

    /// The control @name pressed at its place, after scrolling to it as far as it needs; what the
    /// frames of the press and some after it answered.
    pub fn press(&mut self, name: &str, draw: &mut Draw<'_>) -> Vec<Action> {
        let at = self.scroll_to(name, draw);
        let steps = [
            vec![Event::PointerMoved(at), finger(at, true)],
            vec![finger(at, false)],
            vec![Event::PointerGone],
            Vec::new(),
        ];
        let frames = steps.map(|events| self.frame(events, draw).action);
        frames.into_iter().flatten().collect()
    }

    /// The middle of the control @name, once it is on the screen.
    pub fn scroll_to(&mut self, name: &str, draw: &mut Draw<'_>) -> Pos2 {
        let middle = (self.size / 2.0).to_pos2();
        let mut frame = self.settle(draw);
        for _ in 0..FRAMES_MAX {
            let control = frame.control(name);
            let rect = control
                .unwrap_or_else(|| panic!("no control {name:?} in {:?}", frame.controls))
                .rect;
            // The bar covers the top while the rest scrolls below it.
            let in_bar = [texts::SETTINGS, texts::BACK];
            let bar = in_bar.iter().filter_map(|name| frame.control(name));
            let top = bar.map(|c| c.rect.bottom()).fold(0.0, f32::max);
            if in_bar.contains(&name) || rect.top() >= top && rect.bottom() <= self.size.y {
                return rect.center();
            }
            frame = self.scroll(middle.y - rect.center().y, draw);
        }
        panic!("{name:?} cannot be scrolled to");
    }

    /// What is in the middle of the screen moved down by @by points, as far as it can be; the frame
    /// once it rests.
    pub fn scroll(&mut self, by: f32, draw: &mut Draw<'_>) -> Frame {
        // At once and with an end: egui spreads the turn of a wheel over several frames, and what is
        // left of it at the end of a page would move the next one.
        let wheel = |phase, y| Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, y),
            phase,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        let turn = vec![
            Event::PointerMoved((self.size / 2.0).to_pos2()),
            wheel(TouchPhase::Start, 0.0),
            wheel(TouchPhase::Move, by),
        ];
        self.frame(turn, draw);
        self.frame(vec![wheel(TouchPhase::End, 0.0)], draw);
        self.settle(draw)
    }

    /// @frame, the last one drawn, as a picture.
    pub fn picture(&self, frame: Frame) -> Picture {
        let primitives = self.ctx.tessellate(frame.shapes, frame.density);
        Picture::of(&primitives, &self.textures, self.size, frame.density)
    }
}

/// The texts in @shape, shown inside @clip, added to @texts.
fn painted(shape: &Shape, clip: Rect, texts: &mut Vec<Painted>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|s| painted(s, clip, texts)),
        Shape::Text(text) if !text.galley.job.text.is_empty() => texts.push(Painted {
            text: text.galley.job.text.clone(),
            rect: text.galley.rect.translate(text.pos.to_vec2()),
            clip,
            elided: text.galley.elided,
        }),
        _ => {}
    }
}
