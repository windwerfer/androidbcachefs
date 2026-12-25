// SPDX-License-Identifier: GPL-2.0-only
//! Sizes, colours and the font.

use std::sync::Arc;

use egui::{
    Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    ThemePreference, vec2,
};

/// The least height and width of what can be pressed, in points: Android's 48 dp.
pub(crate) const TOUCH: f32 = 48.0;
/// The most width of the column of text on a wide screen, for text of the usual size.
const COLUMN: f32 = 640.0;
/// How far a finger may move, in points, and how many seconds it may rest for a tap to press. Android's
/// own buttons allow 8 dp and any time; egui's 6 points and 0.8 s are a mouse's.
const TAP_MOVES: f32 = 8.0;
const TAP_RESTS: f64 = 10.0;
/// The space between the parts of a screen, and inside a card.
pub(crate) const GAP: f32 = 12.0;

/// The sizes of text at the factor 1, in points.
const SMALL: f32 = 13.0;
const BODY: f32 = 16.0;
const HEADING: f32 = 21.0;

/// The bounds of the system's factor: Android's own goes from 0.85 to 2.
const SCALES: std::ops::RangeInclusive<f32> = 0.5..=3.0;

const FONT: &str = "device";

/// The font file @font, a `.ttf` or `.otf` file whole, as the one for all text of @ctx. Without one
/// egui has no letter to draw.
pub fn set_font(ctx: &Context, font: Vec<u8>) {
    let mut fonts = FontDefinitions::empty();
    fonts
        .font_data
        .insert(FONT.into(), Arc::new(FontData::from_owned(font)));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec![FONT.into()]);
    }
    ctx.set_fonts(fonts);
}

/// @scale within [`SCALES`]; 0, or no number at all, is 1.
fn factor(scale: f32) -> f32 {
    if scale.is_finite() && scale > 0.0 {
        scale.clamp(*SCALES.start(), *SCALES.end())
    } else {
        1.0
    }
}

pub(crate) fn apply(ctx: &Context, scale: f32, appearance: ThemePreference) {
    let factor = factor(scale);
    ctx.set_theme(appearance);
    ctx.options_mut(|options| {
        options.input_options.max_click_dist = TAP_MOVES;
        options.input_options.max_click_duration = TAP_RESTS;
    });
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, SMALL),
            (TextStyle::Body, BODY),
            (TextStyle::Button, BODY),
            (TextStyle::Monospace, BODY),
            (TextStyle::Heading, HEADING),
        ]
        .map(|(name, size)| (name, FontId::proportional(size * factor)))
        .into();
        let spacing = &mut style.spacing;
        spacing.interact_size = vec2(TOUCH, TOUCH);
        spacing.item_spacing = vec2(8.0, 8.0);
        spacing.button_padding = vec2(12.0, 8.0);
        spacing.icon_width = BODY * factor * 1.25;
        spacing.icon_width_inner = spacing.icon_width * 0.6;
        spacing.icon_spacing = 10.0;
        // A finger that moves on a text scrolls.
        style.interaction.selectable_labels = false;
        let visuals = &mut style.visuals;
        (visuals.warn_fg_color, visuals.error_fg_color) = if visuals.dark_mode {
            (
                Color32::from_rgb(255, 170, 40),
                Color32::from_rgb(255, 100, 90),
            )
        } else {
            (
                Color32::from_rgb(170, 90, 0),
                Color32::from_rgb(190, 20, 20),
            )
        };
        // The text at its strongest: what egui takes for a label is grey.
        let text = if visuals.dark_mode {
            Color32::from_gray(225)
        } else {
            Color32::from_gray(25)
        };
        visuals.widgets.noninteractive.fg_stroke.color = text;
        // Without an outline egui's empty boxes are all but the colour of what is behind them.
        let outline = if visuals.dark_mode { 150 } else { 110 };
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_gray(outline));
    });
}

/// The width of the column of text in @room, for text of the height @body.
pub(crate) fn column(room: f32, body: f32) -> f32 {
    room.min(COLUMN * (body / BODY).max(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Theme;

    /// The contrast of two colours that hide what is behind them (W3C, WCAG 2.2, *contrast ratio*).
    fn contrast(a: Color32, b: Color32) -> f32 {
        let light = |color: Color32| {
            assert!(color.is_opaque(), "{color:?}");
            let linear = |part: u8| {
                let part = f32::from(part) / 255.0;
                if part <= 0.04045 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.r()) + 0.7152 * linear(color.g()) + 0.0722 * linear(color.b())
        };
        let (a, b) = (light(a) + 0.05, light(b) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn texts_marks_and_controls_stand_out_in_both_looks() {
        const TEXT: f32 = 4.5;
        const SHAPE: f32 = 3.0;
        assert!((contrast(Color32::BLACK, Color32::WHITE) - 21.0).abs() < 0.01);
        let ctx = Context::default();
        apply(&ctx, 1.0, ThemePreference::System);
        for theme in [Theme::Light, Theme::Dark] {
            let style = ctx.style_of(theme);
            let visuals = &style.visuals;
            let behind = visuals.panel_fill;
            let widgets = &visuals.widgets;
            let is = |what: &str, a, b, least| {
                let is = contrast(a, b);
                assert!(is >= least, "{theme:?}, {what}: {is}");
            };
            is("text", widgets.noninteractive.fg_stroke.color, behind, TEXT);
            is("attention", visuals.warn_fg_color, behind, SHAPE);
            is("damage", visuals.error_fg_color, behind, SHAPE);
            for (state, of) in [
                ("at rest", &widgets.inactive),
                ("hovered", &widgets.hovered),
                ("pressed", &widgets.active),
            ] {
                assert!(of.bg_stroke.width >= 1.0, "{theme:?}, {state}: no outline");
                is(state, of.bg_stroke.color, behind, SHAPE);
                // The name of a box is on the screen, that of a button on the button; the mark in
                // a box has the colour of its name.
                is(state, of.fg_stroke.color, behind, TEXT);
                is(state, of.fg_stroke.color, of.weak_bg_fill, TEXT);
                is(state, of.fg_stroke.color, of.bg_fill, SHAPE);
            }
        }
    }

    #[test]
    fn a_factor_that_makes_no_sense_is_not_used() {
        for (scale, is) in [
            (1.0, 1.0),
            (2.0, 2.0),
            (0.85, 0.85),
            (0.0, 1.0),
            (-1.0, 1.0),
            (f32::NAN, 1.0),
            (f32::INFINITY, 1.0),
            (100.0, 3.0),
            (0.01, 0.5),
        ] {
            assert_eq!(factor(scale), is, "{scale}");
        }
    }

    #[test]
    fn the_column_is_as_wide_as_the_screen_or_as_reads_well() {
        assert_eq!(column(320.0, BODY), 320.0);
        assert_eq!(column(1280.0, BODY), COLUMN);
        assert_eq!(column(1280.0, BODY * 1.5), COLUMN * 1.5);
        assert_eq!(column(800.0, BODY * 2.0), 800.0);
    }
}
