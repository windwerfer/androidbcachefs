// SPDX-License-Identifier: GPL-2.0-only
//! What scripts/ui-smoke.sh goes by, so only in debug builds (the feature `debug-image`) and in tests:
//! logcat gets the state of the screen, which controls are on it and where, whenever that changes, and
//! how many frames were drawn. A disk is named by its root's id alone.

use std::fmt::Write as _;
use std::time::Duration;

use abfs_ui::egui::accesskit::{Node, Role, Toggled};
use abfs_ui::egui::{Context, FullOutput, Rect, Theme, pos2};

use super::input::Window;
use crate::state::{Access, Snapshot};

/// The most frames that are drawn without a line about them.
const FRAMES_MAX: u32 = 60;

/// What was logged, and the frames that were not yet.
#[derive(Debug, Default)]
pub(super) struct Watch {
    /// The newest [`screen`].
    pub(super) screen: String,
    /// All of them so far.
    frames: u64,
    new: u32,
    took: Duration,
    longest: Duration,
}

impl Watch {
    /// A frame that showed @screen was drawn in @took; it began @at seconds after the first call about the
    /// screens. @rests: no other is due at once. What is to be logged.
    pub(super) fn drawn(
        &mut self,
        screen: String,
        at: f64,
        took: Duration,
        rests: bool,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        self.frames += 1;
        self.new += 1;
        self.took += took;
        self.longest = self.longest.max(took);
        if self.frames == 1 || rests || self.new >= FRAMES_MAX {
            let ms = |of: Duration| of.as_secs_f64() * 1000.0;
            lines.push(format!(
                "ui-smoke: frames={} new={} ms={:.1} longest={:.1} at={:.3}",
                self.frames,
                self.new,
                ms(self.took),
                ms(self.longest),
                at + took.as_secs_f64(),
            ));
            (self.new, self.took, self.longest) = (0, Duration::ZERO, Duration::ZERO);
        }
        if self.screen != screen {
            lines.push(screen.clone());
            self.screen = screen;
        }
        lines
    }
}

/// The frame @output of @snapshot on a surface of @size pixels as a line: words `name=value`, then after
/// each ` | ` a control, its name and ` @left,top,right,bottom` in pixels of the surface, from the top
/// down, also those that would have to be scrolled to.
pub(super) fn screen(
    ctx: &Context,
    window: &Window,
    size: [u32; 2],
    snapshot: &Snapshot,
    output: &FullOutput,
) -> String {
    let scale = output.pixels_per_point;
    let [night, dark] = [window.night, ctx.theme() == Theme::Dark].map(u8::from);
    let unverified = if snapshot.settings.unverified_too {
        "on"
    } else {
        "off"
    };
    let mut line = format!(
        "ui-smoke: screen size={}x{} area={} density={:.2} text={:.2} night={night} dark={dark} \
         unverified={unverified} opening={} failed={} stopped={} disks=",
        size[0],
        size[1],
        pixels(window.area(size), scale),
        window.density,
        window.text_scale,
        snapshot.opening.len(),
        u8::from(snapshot.failure.is_some()),
        u8::from(snapshot.stopped.is_some()),
    );
    let disks = snapshot.disks.iter().map(|disk| {
        let open = if disk.access == Access::Open {
            "open"
        } else {
            "shut"
        };
        format!("{}:{open}:{:?}", disk.root_id, disk.known())
    });
    line += &disks.collect::<Vec<_>>().join(",");
    for (node, rect) in controls(output) {
        let name = node.label().unwrap_or_default();
        // A String takes every write.
        let _ = write!(line, " | {name} @{}", pixels(rect, scale));
        line += match node.toggled() {
            Some(Toggled::True) => " on",
            Some(Toggled::False) => " off",
            _ => "",
        };
        if node.is_disabled() {
            line += " disabled";
        }
    }
    line
}

/// What can be pressed, from the top down: egui gives it in the order of a hash map, and only to a
/// context with `enable_accesskit`.
fn controls(output: &FullOutput) -> Vec<(&Node, Rect)> {
    let tree = output.platform_output.accesskit_update.as_ref();
    let nodes = tree.into_iter().flat_map(|tree| &tree.nodes);
    let mut controls: Vec<(&Node, Rect)> = nodes
        .filter_map(|(_, node)| {
            let is_one = matches!(
                node.role(),
                Role::Button | Role::CheckBox | Role::RadioButton
            );
            let at = node.bounds().filter(|_| is_one)?;
            let (from, to) = (
                pos2(at.x0 as f32, at.y0 as f32),
                pos2(at.x1 as f32, at.y1 as f32),
            );
            Some((node, Rect::from_min_max(from, to)))
        })
        .collect();
    controls.sort_by(|(_, a), (_, b)| {
        let top = a.top().total_cmp(&b.top());
        top.then(a.left().total_cmp(&b.left()))
    });
    controls
}

/// @rect, in points, in pixels.
fn pixels(rect: Rect, scale: f32) -> String {
    let sides = [rect.left(), rect.top(), rect.right(), rect.bottom()];
    sides
        .map(|side| ((side * scale).round() as i32).to_string())
        .join(",")
}
