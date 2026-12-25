// SPDX-License-Identifier: GPL-2.0-only
//! What Java tells of the window and of fingers, checked and put into egui's words.

use abfs_ui::egui::{
    Event, Modifiers, PointerButton, Pos2, Rect, TouchDeviceId, TouchId, TouchPhase, pos2, vec2,
};

/// The pixels in a point that a screen can have: Android's own go from 0.75 to 4, and the user can
/// change them.
const DENSITIES: std::ops::RangeInclusive<f32> = 0.5..=10.0;

/// What Android says of the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    /// Pixels in a point (`DisplayMetrics.density`).
    pub(super) density: f32,
    /// The system's factor for the size of text, as it came: tools/ui checks it.
    pub(super) text_scale: f32,
    /// Whether the system is dark.
    pub(super) night: bool,
    /// What the system's bars and a cut-out cover, in pixels: left, top, right, bottom.
    insets: [f32; 4],
}

impl Default for Window {
    fn default() -> Window {
        Window::new(1.0, 1.0, false, [0; 4])
    }
}

impl Window {
    /// A density that no screen has is 1, an inset below 0 is 0.
    pub fn new(density: f32, text_scale: f32, night: bool, insets: [i32; 4]) -> Window {
        Window {
            density: if DENSITIES.contains(&density) {
                density
            } else {
                1.0
            },
            text_scale,
            night,
            insets: insets.map(|inset| inset.max(0) as f32),
        }
    }

    /// A place in pixels, in points.
    pub(super) fn point(&self, x: f32, y: f32) -> Pos2 {
        pos2(x / self.density, y / self.density)
    }

    /// The part of a surface of @size pixels that nothing covers, in points. Insets that would leave
    /// nothing of a side are not used there.
    pub(super) fn area(&self, size: [u32; 2]) -> Rect {
        let [left, top, right, bottom] = self.insets;
        let side = |before: f32, after: f32, all: u32| {
            let all = all as f32;
            if before + after < all {
                (before, all - after)
            } else {
                (0.0, all)
            }
        };
        let (left, right) = side(left, right, size[0]);
        let (top, bottom) = side(top, bottom, size[1]);
        Rect::from_min_max(self.point(left, top), self.point(right, bottom))
    }
}

/// @size of a surface; None if there is nothing to draw on.
pub(super) fn pixels(size: [i32; 2]) -> Option<[u32; 2]> {
    let side = |of: i32| u32::try_from(of).ok().filter(|of| *of > 0);
    Some([side(size[0])?, side(size[1])?])
}

/// `MotionEvent`'s masked actions.
const ACTION_DOWN: i32 = 0;
const ACTION_UP: i32 = 1;
const ACTION_MOVE: i32 = 2;
const ACTION_CANCEL: i32 = 3;
const ACTION_POINTER_UP: i32 = 6;

/// Farther from any place than a finger moves in a press.
const FAR: f32 = 100_000.0;

/// The finger that acts, the first one put down: the screens need no second one.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Finger {
    /// Android's id of it, and where it was last.
    down: Option<(i32, Pos2)>,
}

fn touch(id: i32, phase: TouchPhase, pos: Pos2) -> Event {
    // The touch itself moves nothing, but by it egui knows that there is a touch screen, on which a
    // drag scrolls.
    Event::Touch {
        device_id: TouchDeviceId(0),
        id: TouchId::from(id),
        phase,
        pos,
        force: None,
    }
}

/// What tells egui before the first touch that there is a touch screen: the first drag would not
/// scroll without it.
pub(super) fn touch_screen() -> Event {
    touch(0, TouchPhase::Cancel, Pos2::ZERO)
}

fn button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

impl Finger {
    /// What the masked action @action of the pointer @pointer at @at means. What makes no sense
    /// means nothing, or ends the press without an effect.
    pub(super) fn event(&mut self, action: i32, pointer: i32, at: Pos2) -> Vec<Event> {
        let is_it = self.down.is_some_and(|(id, _)| id == pointer);
        match action {
            ACTION_DOWN => {
                // One still down was lifted without a word.
                let mut events = self.cancel();
                if pointer >= 0 && at.is_finite() {
                    self.down = Some((pointer, at));
                    events.extend([
                        touch(pointer, TouchPhase::Start, at),
                        Event::PointerMoved(at),
                        button(at, true),
                    ]);
                }
                events
            }
            ACTION_MOVE if is_it && at.is_finite() => {
                self.down = Some((pointer, at));
                vec![
                    touch(pointer, TouchPhase::Move, at),
                    Event::PointerMoved(at),
                ]
            }
            ACTION_UP | ACTION_POINTER_UP if is_it && at.is_finite() => {
                self.down = None;
                vec![
                    touch(pointer, TouchPhase::End, at),
                    button(at, false),
                    Event::PointerGone,
                ]
            }
            // The last finger is up, so ours is too.
            ACTION_UP | ACTION_CANCEL => self.cancel(),
            ACTION_POINTER_UP if is_it => self.cancel(),
            _ => Vec::new(),
        }
    }

    /// The finger taken off so that nothing is pressed.
    pub(super) fn cancel(&mut self) -> Vec<Event> {
        let Some((id, at)) = self.down.take() else {
            return Vec::new();
        };
        // egui has no word for it. To it a press that once was far away is none any more; it is back
        // at its place in the same frame, so nothing scrolls either.
        vec![
            touch(id, TouchPhase::Cancel, at),
            Event::PointerMoved(at + vec2(FAR, FAR)),
            Event::PointerMoved(at),
            button(at, false),
            Event::PointerGone,
        ]
    }
}
