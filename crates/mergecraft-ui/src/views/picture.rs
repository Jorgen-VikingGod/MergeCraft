//! A picture's diff: the old and the new version on top of each other, with a divider to drag
//! between them (old on its left, new on its right), in a frame that says what happened.

use egui::{
    Align2, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, pos2, vec2,
};

use super::Cx;
use super::widgets::{placeholder, status_color};
use crate::app::{DiffPane, Message, PaneKey};
use crate::i18n::{tr, trf};
use crate::logic::{file_size, picture_scale};
use crate::picture::{Picture, Side};
use crate::theme::mix;

/// Room for the line below the picture.
const CAPTION: f32 = 40.0;
const MARGIN: f32 = 24.0;
const FRAME: f32 = 2.0;
const KNOB: f32 = 11.0;
const CHECK: f32 = 8.0;

pub fn view(ui: &mut Ui, cx: &Cx, pane: &DiffPane, key: PaneKey) {
    let look = cx.look();
    let c = &look.c;
    let Some(pictures) = &pane.pictures else {
        placeholder(ui, look, "Loading picture…");
        return;
    };
    let (old, new) = (pictures.old.picture(), pictures.new.picture());
    if old.is_none() && new.is_none() {
        placeholder(ui, look, "This picture can't be shown");
        return;
    }
    let body = ui.available_rect_before_wrap();
    ui.allocate_rect(body, Sense::hover());
    let room = Rect::from_min_max(body.min, body.max - vec2(0.0, CAPTION)).shrink(MARGIN);
    if room.width() < 1.0 || room.height() < 1.0 {
        return;
    }
    // Both at one scale, from the same corner, so that what didn't change stays in place.
    let size = [old, new]
        .into_iter()
        .flatten()
        .fold(Vec2::ZERO, |size, picture| size.max(pixels(picture)));
    let scale = picture_scale(size, room.size(), ui.ctx().pixels_per_point());
    let canvas = Rect::from_center_size(room.center(), size * scale);
    let both = !matches!(pictures.old, Side::Absent) && !matches!(pictures.new, Side::Absent);
    let divider = canvas.left() + canvas.width() * pane.picture_split;

    let (left, right) = if both {
        (
            Rect::from_min_max(canvas.min, pos2(divider, canvas.bottom())),
            Rect::from_min_max(pos2(divider, canvas.top()), canvas.max),
        )
    } else {
        (canvas, canvas)
    };
    for (side, clip) in [(&pictures.old, left), (&pictures.new, right)] {
        match side {
            Side::Absent => {}
            Side::Shown(picture) => draw(ui, cx, picture, canvas.min, scale, clip),
            Side::Unreadable => {
                ui.painter()
                    .with_clip_rect(clip.intersect(ui.clip_rect()))
                    .text(
                        clip.center(),
                        Align2::CENTER_CENTER,
                        tr("This picture can't be shown"),
                        look.ui(13.0),
                        c.text_muted,
                    );
            }
        }
    }
    ui.painter().rect_stroke(
        canvas,
        CornerRadius::ZERO,
        Stroke::new(FRAME, status_color(c, pictures.status())),
        StrokeKind::Outside,
    );
    if both {
        // The whole picture takes the pointer: a click moves the divider there.
        let response = ui.interact(
            canvas.expand2(vec2(KNOB, 0.0)),
            ui.scope_id().with(("picture-divider", key as u8)),
            Sense::click_and_drag(),
        );
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
        }
        if (response.dragged() || response.clicked())
            && let Some(at) = response.interact_pointer_pos()
        {
            let split = ((at.x - canvas.left()) / canvas.width()).clamp(0.0, 1.0);
            cx.send(Message::PictureSplit(key, split));
        }
        draw_divider(ui, cx, canvas, divider);
    }

    let middle = body.bottom() - CAPTION / 2.0;
    let font = look.ui(12.0);
    let painter = ui.painter();
    let caption = |label: &str, side: &Side| {
        let details = side.picture().map_or_else(|| "–".to_owned(), describe);
        trf(label, &[("details", &details)])
    };
    if both {
        // Each under its own side, as far apart as the pane allows.
        painter.text(
            pos2(body.center().x - 16.0, middle),
            Align2::RIGHT_CENTER,
            caption("Old: {details}", &pictures.old),
            font.clone(),
            c.diff_del_text,
        );
        painter.text(
            pos2(body.center().x + 16.0, middle),
            Align2::LEFT_CENTER,
            caption("New: {details}", &pictures.new),
            font,
            c.diff_add_text,
        );
    } else if let Some(picture) = old.or(new) {
        let (label, color) = if old.is_some() {
            ("Deleted: {details}", c.diff_del_text)
        } else {
            ("Added: {details}", c.diff_add_text)
        };
        painter.text(
            pos2(body.center().x, middle),
            Align2::CENTER_CENTER,
            trf(label, &[("details", &describe(picture))]),
            font,
            color,
        );
    }
}

fn pixels(picture: &Picture) -> Vec2 {
    vec2(picture.size[0] as f32, picture.size[1] as f32)
}

/// "1920 × 1200 · 307 KB"
fn describe(picture: &Picture) -> String {
    let [width, height] = picture.size;
    format!("{width} × {height} · {}", file_size(picture.bytes))
}

/// The part of a picture inside `clip`, over a chequered ground that shows where it is
/// transparent.
fn draw(ui: &Ui, cx: &Cx, picture: &Picture, corner: Pos2, scale: f32, clip: Rect) {
    let c = cx.c();
    let rect = Rect::from_min_size(corner, pixels(picture) * scale);
    let seen = rect.intersect(clip).intersect(ui.clip_rect());
    if !seen.is_positive() {
        return;
    }
    let painter = ui.painter().with_clip_rect(seen);
    let (one, other) = (mix(c.bg, c.text, 0.08), mix(c.bg, c.text, 0.18));
    painter.rect_filled(rect, 0.0, one);
    let column = |x: f32| ((x - rect.left()) / CHECK).floor() as i32;
    let row = |y: f32| ((y - rect.top()) / CHECK).floor() as i32;
    let mut ground = egui::Mesh::default();
    for y in row(seen.top())..=row(seen.bottom()) {
        for x in column(seen.left())..=column(seen.right()) {
            if (x + y) % 2 == 0 {
                let at = rect.min + vec2(x as f32, y as f32) * CHECK;
                ground.add_colored_rect(Rect::from_min_size(at, Vec2::splat(CHECK)), other);
            }
        }
    }
    painter.add(Shape::mesh(ground));
    painter.image(
        picture.texture(ui.ctx()).id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn draw_divider(ui: &Ui, cx: &Cx, canvas: Rect, x: f32) {
    let c = cx.c();
    let painter = ui.painter();
    // A dark edge keeps the line visible on a picture of its own colour.
    painter.vline(x, canvas.y_range(), Stroke::new(4.0, c.shadow));
    painter.vline(x, canvas.y_range(), Stroke::new(2.0, c.accent));
    let knob = pos2(x, canvas.center().y);
    painter.circle(knob, KNOB, c.accent, Stroke::new(1.0, c.shadow));
    for way in [-1.0, 1.0] {
        painter.add(Shape::convex_polygon(
            vec![
                knob + vec2(way * 7.5, 0.0),
                knob + vec2(way * 3.0, -4.0),
                knob + vec2(way * 3.0, 4.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));
    }
}
