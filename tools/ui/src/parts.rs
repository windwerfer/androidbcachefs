// SPDX-License-Identifier: GPL-2.0-only
//! What several screens are made of. Marks and icons are painted, as a device's font may lack them.

use egui::{
    Align, AsIdSalt, Button, Checkbox, Color32, Frame, Label, Layout, Pos2, Rect, Response,
    RichText, Role, Sense, Shape, Stroke, TextStyle, Ui, UiBuilder, Vec2, WidgetInfo, vec2,
};

use crate::look::{self, GAP, TOUCH};
use crate::{Line, Weight, texts};

/// @add in a column in the middle of @ui.
pub(crate) fn column<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let room = ui.available_rect_before_wrap();
    let width = look::column(room.width(), ui.text_style_height(&TextStyle::Body));
    let left = room.left() + (room.width() - width) / 2.0;
    let rect = Rect::from_min_size(Pos2::new(left, room.top()), vec2(width, room.height()));
    let scope = ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.set_width(width);
        add(ui)
    });
    scope.inner
}

pub(crate) fn text(ui: &mut Ui, text: impl Into<RichText>) {
    ui.add(Label::new(text.into()).wrap());
}

pub(crate) fn small(ui: &mut Ui, of: &str) {
    text(ui, RichText::new(of).small());
}

pub(crate) fn title(ui: &mut Ui, of: &str) {
    text(ui, RichText::new(of).heading());
}

/// A part of a screen with a frame around it, as wide as the column.
pub(crate) fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let frame = Frame::group(ui.style()).inner_margin(GAP);
    let card = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    card.inner
}

/// A button as wide as the column, its text on as many lines as it needs; whether it was pressed.
/// @key is what it does and to what, unlike that of any other button. egui itself tells widgets
/// apart by their number on the screen (also in `push_id`), so a press held while something appears
/// above would end on another button. One that moved away from the finger is not pressed either.
pub(crate) fn button(ui: &mut Ui, key: impl AsIdSalt, text: &str) -> bool {
    button_if(ui, true, key, text)
}

/// As [`button`]; unless it is @enabled it looks so and takes no press.
pub(crate) fn button_if(ui: &mut Ui, enabled: bool, key: impl AsIdSalt, text: &str) -> bool {
    let id = ui.scope_id().with(key);
    let scope = ui.scope_builder(UiBuilder::new().scope_id(id), |ui| {
        let row =
            ui.vertical_centered_justified(|ui| ui.add_enabled(enabled, Button::new(text).wrap()));
        row.inner
    });
    enabled && pressed(ui, &scope.inner)
}

/// Whether @control was pressed, and is still where the pointer is.
fn pressed(ui: &Ui, control: &Response) -> bool {
    let near = control.rect.expand(ui.style().interaction.interact_radius);
    // Without a pointer it was pressed by a key.
    let is_there = control
        .interact_pointer_pos()
        .is_none_or(|at| near.contains(at));
    control.clicked() && is_there
}

/// A box that shows @on; whether it was pressed. The app changes what it stands for: until it did, the
/// box shows what is. @key as of a [`button`].
pub(crate) fn check_box(ui: &mut Ui, key: impl AsIdSalt, on: bool, text: &str) -> bool {
    let id = ui.scope_id().with(key);
    let scope = ui.scope_builder(UiBuilder::new().scope_id(id), |ui| {
        let mut shown = on;
        ui.add(Checkbox::new(&mut shown, text))
    });
    pressed(ui, &scope.inner)
}

/// @line behind the mark of its weight.
pub(crate) fn line(ui: &mut Ui, line: &Line) {
    let color = match line.weight {
        Weight::Plain => return text(ui, line.text.as_str()),
        Weight::Attention => ui.visuals().warn_fg_color,
        Weight::Damage => ui.visuals().error_fg_color,
    };
    ui.horizontal_top(|ui| {
        let height = ui.text_style_height(&TextStyle::Body);
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(height), Sense::hover());
        let rect = rect.shrink(height * 0.15);
        ui.painter().add(match line.weight {
            Weight::Damage => triangle(rect, color),
            Weight::Plain | Weight::Attention => {
                Shape::circle_filled(rect.center(), rect.width() * 0.35, color)
            }
        });
        text(ui, line.text.as_str());
    });
}

/// That the settings are not kept, if they are @unsaved.
pub(crate) fn unsaved(ui: &mut Ui, unsaved: bool) {
    if unsaved {
        let told = Line {
            weight: Weight::Attention,
            text: texts::NOT_SAVED.into(),
        };
        card(ui, |ui| line(ui, &told));
        ui.add_space(GAP);
    }
}

/// What a full report can hold.
pub(crate) fn full_report_warning(ui: &mut Ui) {
    let told = Line {
        weight: Weight::Damage,
        text: texts::ABOUT_FULL.into(),
    };
    line(ui, &told);
}

fn triangle(rect: Rect, color: Color32) -> Shape {
    let corners = vec![rect.center_top(), rect.right_bottom(), rect.left_bottom()];
    Shape::convex_polygon(corners, color, Stroke::NONE)
}

/// A button with the icon that @paint makes in a rectangle, @name being what it does.
fn icon(ui: &mut Ui, name: &str, paint: impl FnOnce(Rect, Stroke) -> Vec<Shape>) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(TOUCH), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
    let visuals = *ui.style().interact(&response);
    if response.hovered() || response.has_focus() {
        ui.painter()
            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    let stroke = Stroke::new(2.0, visuals.text_color());
    ui.painter().extend(paint(rect.shrink(TOUCH / 4.0), stroke));
    response
}

/// A gear in @rect: a ring with teeth.
fn gear(rect: Rect, stroke: Stroke) -> Vec<Shape> {
    const TEETH: u8 = 8;
    let (center, radius) = (rect.center(), rect.width() / 2.0);
    let tooth = |i: u8| {
        let way = Vec2::angled(std::f32::consts::TAU * f32::from(i) / f32::from(TEETH));
        let ends = [center + way * radius * 0.7, center + way * radius];
        Shape::line_segment(ends, Stroke::new(stroke.width * 2.0, stroke.color))
    };
    let mut shapes: Vec<Shape> = (0..TEETH).map(tooth).collect();
    shapes.push(Shape::circle_stroke(center, radius * 0.7, stroke));
    shapes.push(Shape::circle_stroke(center, radius * 0.25, stroke));
    shapes
}

/// An arrow to the left in @rect.
fn arrow(rect: Rect, stroke: Stroke) -> Vec<Shape> {
    let (tip, half) = (rect.left_center(), rect.height() / 2.0);
    let ends = [
        rect.right_center(),
        tip + vec2(half, -half),
        tip + vec2(half, half),
    ];
    ends.map(|end| Shape::line_segment([tip, end], stroke))
        .into()
}

/// @of, one word, as a title in what is left of a row: smaller if it would not fit, never on two lines.
fn word_title(ui: &mut Ui, of: &str) {
    let font = TextStyle::Heading.resolve(ui.style());
    let color = ui.visuals().text_color();
    let galley = ui
        .painter()
        .layout_no_wrap(of.to_string(), font.clone(), color);
    let (width, room) = (galley.size().x, ui.available_width());
    let size = if width > room {
        (font.size * room / width).floor().max(1.0)
    } else {
        font.size
    };
    ui.add(Label::new(RichText::new(of).heading().size(size)).extend());
}

/// The bar of the first screen; whether the gear was pressed.
pub(crate) fn gear_bar(ui: &mut Ui, name: &str) -> bool {
    crate::bar(ui, |ui| {
        // The outer one is as high as a button: a layout alone would be as high as the screen.
        let row = ui.horizontal(|ui| {
            let from_right = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let pressed = icon(ui, texts::SETTINGS, gear).clicked();
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    word_title(ui, name);
                });
                pressed
            });
            from_right.inner
        });
        row.inner
    })
}

/// The bar of any other screen; whether the arrow back was pressed.
pub(crate) fn back_bar(ui: &mut Ui, name: &str) -> bool {
    crate::bar(ui, |ui| {
        let row = ui.horizontal(|ui| {
            let pressed = icon(ui, texts::BACK, arrow).clicked();
            title(ui, name);
            pressed
        });
        row.inner
    })
}
