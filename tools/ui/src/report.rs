// SPDX-License-Identifier: GPL-2.0-only
//! A report to be read before it is shared. It can have thousands of lines, so where each one is gets
//! measured once, a part of them in each frame, and only those on the screen are laid out and drawn.

use std::ops::Range;
use std::sync::Arc;

use egui::{Sense, TextStyle, Ui, pos2, vec2};

use crate::look::GAP;
use crate::{Action, Form, parts};

/// So many bytes of the text are measured in a frame, and the rest of the last line.
const MEASURED: usize = 8 << 10;
/// The space below each line, in points: a line that is wrapped has none inside it.
const BETWEEN: f32 = 4.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Report {
    form: Form,
    text: Arc<str>,
    /// How many were opened with it.
    pub(crate) number: u64,
    lines: Lines,
}

/// The lines of a text from its top on, as far as they were measured.
#[derive(Debug, Clone, Default, PartialEq)]
struct Lines {
    /// The width they are wrapped at, the size of the letters and the pixels in a point.
    at: [f32; 3],
    /// Where each ends in the text, and how far below the top of the first one the next one begins.
    ends: Vec<(usize, f32)>,
}

impl Lines {
    /// Where line @i begins, as [`Lines::ends`] has it.
    fn start(&self, i: usize) -> (usize, f32) {
        match i.checked_sub(1).map(|before| self.ends[before]) {
            Some((end, bottom)) => (end + 1, bottom),
            None => (0, 0.0),
        }
    }

    /// Goes on with @text, or begins again if @at is another than before; @height tells that of a line.
    fn measure(&mut self, at: [f32; 3], text: &str, mut height: impl FnMut(&str) -> f32) {
        if self.at != at {
            (self.at, self.ends) = (at, Vec::new());
        }
        let (mut from, mut top) = self.start(self.ends.len());
        let until = from + MEASURED;
        while from < text.len().min(until) {
            let end = text[from..].find('\n').map_or(text.len(), |n| from + n);
            top += height(&text[from..end]) + BETWEEN;
            self.ends.push((end, top));
            from = end + 1;
        }
    }

    fn height(&self) -> f32 {
        self.start(self.ends.len()).1
    }

    /// Those with a part between @top and @bottom.
    fn between(&self, top: f32, bottom: f32) -> Range<usize> {
        let first = self.ends.partition_point(|(_, end)| *end < top);
        let after = self.ends.partition_point(|(_, end)| *end < bottom);
        first..(after + 1).min(self.ends.len())
    }
}

impl Report {
    pub(crate) fn new(form: Form, text: Arc<str>, number: u64) -> Report {
        Report {
            form,
            text,
            number,
            lines: Lines::default(),
        }
    }

    /// What is shown given to another app.
    pub(crate) fn share(&self) -> Action {
        Action::ShareText(Arc::clone(&self.text))
    }

    pub(crate) fn draw(&mut self, ui: &mut Ui) {
        if self.form == Form::Full {
            parts::full_report_warning(ui);
            ui.add_space(GAP);
        }
        let painter = ui.painter().clone();
        let font = TextStyle::Small.resolve(ui.style());
        let color = ui.visuals().text_color();
        let width = ui.available_width();
        let at = [width, font.size, ui.pixels_per_point()];
        let lay = |line: &str| painter.layout(line.to_string(), font.clone(), color, width);
        self.lines
            .measure(at, &self.text, |line| lay(line).size().y);
        let size = vec2(width, self.lines.height());
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let seen = painter.clip_rect().translate(-rect.min.to_vec2());
        for i in self.lines.between(seen.top(), seen.bottom()) {
            let (from, top) = self.lines.start(i);
            let (end, _) = self.lines.ends[i];
            let place = pos2(rect.left(), rect.top() + top);
            painter.galley(place, lay(&self.text[from..end]), color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: [f32; 3] = [100.0, 13.0, 2.0];

    /// @text measured until nothing is left, each line one point high for each of its bytes.
    fn measured(text: &str) -> Lines {
        let mut lines = Lines::default();
        loop {
            let (before, mut bytes, mut last) = (lines.ends.len(), 0, 0);
            lines.measure(AT, text, |line| {
                last = line.len();
                bytes += last;
                last as f32
            });
            assert!(bytes - last <= MEASURED, "{bytes} bytes in a frame");
            if lines.ends.len() == before {
                return lines;
            }
        }
    }

    fn of<'a>(lines: &Lines, text: &'a str, range: Range<usize>) -> Vec<&'a str> {
        range
            .map(|i| &text[lines.start(i).0..lines.ends[i].0])
            .collect()
    }

    #[test]
    fn a_text_is_measured_in_parts_and_every_line_of_it_once() {
        let long: String = (0..5000).map(|i| format!("line {i}\n")).collect();
        let one = "\u{fffd}".repeat(MEASURED);
        for text in ["", "a", "a\n", "\n\n", "a\n\nb", &one, &long] {
            let lines = measured(text);
            let all = of(&lines, text, 0..lines.ends.len());
            assert_eq!(all, text.lines().collect::<Vec<_>>());
            let height: f32 = all.iter().map(|line| line.len() as f32 + BETWEEN).sum();
            assert_eq!(lines.height(), height);
        }
    }

    #[test]
    fn only_the_lines_on_the_screen_are_named() {
        // They end at 6, 14, 18 and 25.
        let text = "ab\ncdef\n\nghi";
        let lines = measured(text);
        let cases: [(f32, f32, &[&str]); 5] = [
            (0.0, 100.0, &["ab", "cdef", "", "ghi"]),
            (0.0, 5.0, &["ab"]),
            (7.0, 13.0, &["cdef"]),
            (15.0, 20.0, &["", "ghi"]),
            (30.0, 40.0, &[]),
        ];
        for (top, bottom, seen) in cases {
            let is = of(&lines, text, lines.between(top, bottom));
            assert_eq!(is, seen, "{top} to {bottom}");
        }
        assert!(Lines::default().between(0.0, 100.0).is_empty());
    }

    #[test]
    fn another_width_is_measured_anew() {
        let text = "ab\ncd";
        let mut lines = measured(text);
        lines.measure(AT, text, |_| panic!("measured already"));
        lines.measure([50.0, 13.0, 2.0], text, |_| 10.0);
        assert_eq!(lines.height(), 2.0 * (10.0 + BETWEEN));
    }
}
