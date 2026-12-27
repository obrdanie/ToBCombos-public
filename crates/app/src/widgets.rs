//! The app's own controls, and the letter tiles.

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Painter, Pos2, Rect, Response, Role,
    Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob,
    text::TextFormat, vec2,
};
use tob_core::Kind;

use crate::state::UNSURE;
use crate::theme::{
    self, AMBER, AMBER_HOVER, BODY, CONTROL, CORAL, CREAM, CREAM_DIM, INK, LINE, MUTED, ON_TILE,
    RADIUS, RAISED, RAISED_HOVER, SMALL, SURFACE, TEXT, bold, kind_color, regular,
};

/// Width and height of the coloured shape that shows a word's kind.
pub const MARKER_SIZE: f32 = 9.0;

/// Text width without wrapping.
fn width(ui: &Ui, text: &str, font: FontId) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), font, TEXT)
        .size()
        .x
}

/// The outline of whatever has the keyboard focus.
fn focus_ring(ui: &Ui, response: &Response, rect: Rect) {
    if response.has_focus() {
        let ring = Stroke::new(1.5, TEXT);
        ui.painter()
            .rect_stroke(rect.expand(2.0), RADIUS + 2, ring, StrokeKind::Outside);
    }
}

/// How strongly to show that the pointer is on something, from 0 to 1.
fn hover(ui: &Ui, response: &Response) -> f32 {
    let on = response.hovered() || response.has_focus();
    ui.ctx().animate_bool_responsive(response.id, on)
}

/// Something pressed becomes slightly smaller.
fn pressed(response: &Response, rect: Rect) -> Rect {
    if response.is_pointer_button_down_on() {
        rect.shrink2(vec2(1.5, 1.0))
    } else {
        rect
    }
}

/// The main action, with the key that does the same.
pub fn scan_button(ui: &mut Ui, enabled: bool, key: &str) -> Response {
    let label = "Scan";
    let label_width = width(ui, label, bold(18.0));
    let key_width = width(ui, key, bold(SMALL)) + 12.0;
    let size = vec2(18.0 + label_width + 12.0 + key_width + 10.0, 40.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let fill = if enabled {
        AMBER.lerp_to_gamma(AMBER_HOVER, hover(ui, &response))
    } else {
        CREAM_DIM
    };
    let face = pressed(&response, rect);
    ui.painter().rect_filled(face, RADIUS + 2, fill);
    let y = face.center().y;
    let left = pos2(rect.left() + 18.0, y);
    ui.painter()
        .text(left, Align2::LEFT_CENTER, label, bold(18.0), ON_TILE);
    let cap = Rect::from_center_size(
        pos2(rect.right() - 10.0 - key_width / 2.0, y),
        vec2(key_width, 22.0),
    );
    ui.painter()
        .rect_filled(cap, 5, ON_TILE.gamma_multiply(0.16));
    ui.painter().text(
        cap.center(),
        Align2::CENTER_CENTER,
        key,
        bold(SMALL),
        ON_TILE,
    );
    focus_ring(ui, &response, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// An amber button for the way out of an empty or failed view.
pub fn primary_button(ui: &mut Ui, label: &str) -> Response {
    let size = vec2(width(ui, label, bold(BODY)) + 32.0, 36.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let fill = AMBER.lerp_to_gamma(AMBER_HOVER, hover(ui, &response));
    let face = pressed(&response, rect);
    ui.painter().rect_filled(face, RADIUS, fill);
    ui.painter().text(
        face.center(),
        Align2::CENTER_CENTER,
        label,
        bold(BODY),
        ON_TILE,
    );
    focus_ring(ui, &response, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A button without a background until the pointer is on it, for the least important actions.
pub fn quiet_button(ui: &mut Ui, label: &str) -> Response {
    let size = vec2(width(ui, label, regular(BODY)) + 16.0, CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    let on = hover(ui, &response);
    let face = pressed(&response, rect);
    ui.painter()
        .rect_filled(face, RADIUS, RAISED.gamma_multiply(on));
    ui.painter().text(
        face.center(),
        Align2::CENTER_CENTER,
        label,
        regular(BODY),
        MUTED.lerp_to_gamma(TEXT, on),
    );
    focus_ring(ui, &response, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// A few choices of which one holds. The highlight slides to the chosen one.
pub fn segments<T: Copy + PartialEq>(ui: &mut Ui, value: &mut T, choices: &[(T, &str)]) {
    const INSET: f32 = 3.0;
    let widths: Vec<f32> = choices
        .iter()
        .map(|(_, label)| width(ui, label, bold(BODY)) + 22.0)
        .collect();
    let size = vec2(widths.iter().sum::<f32>() + 2.0 * INSET, CONTROL);
    let (outer, whole) = ui.allocate_exact_size(size, Sense::hover());
    let mut rects = Vec::new();
    let mut x = outer.left() + INSET;
    for width in widths {
        rects.push(Rect::from_min_size(
            pos2(x, outer.top() + INSET),
            vec2(width, CONTROL - 2.0 * INSET),
        ));
        x += width;
    }
    let responses: Vec<Response> = rects
        .iter()
        .enumerate()
        .map(|(index, rect)| ui.interact(*rect, whole.id.with(index), Sense::click()))
        .collect();
    for (response, (choice, _)) in responses.iter().zip(choices) {
        if response.clicked() {
            *value = *choice;
        }
    }

    ui.painter().rect_filled(outer, RADIUS, RAISED);
    if let Some(chosen) = choices.iter().position(|(choice, _)| choice == value) {
        let time = ui.style().animation_time;
        let slide = |name: &str, target| {
            let id = whole.id.with(name);
            ui.ctx().animate_value_with_time(id, target, time)
        };
        // Measured from the left, so that it does not slide when the window is resized.
        let left = slide("left", rects[chosen].left() - outer.left());
        let right = slide("right", rects[chosen].right() - outer.left());
        let thumb = Rect::from_x_y_ranges(
            outer.left() + left..=outer.left() + right,
            rects[chosen].y_range(),
        );
        ui.painter().rect_filled(thumb, RADIUS - 2, AMBER);
    }
    for ((choice, label), response) in choices.iter().zip(responses) {
        let chosen = choice == value;
        response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, *label));
        let on = ui
            .ctx()
            .animate_bool_responsive(response.id.with("chosen"), chosen);
        let idle = MUTED.lerp_to_gamma(TEXT, hover(ui, &response));
        ui.painter().text(
            response.rect.center(),
            Align2::CENTER_CENTER,
            label,
            bold(BODY),
            idle.lerp_to_gamma(ON_TILE, on),
        );
        focus_ring(ui, &response, response.rect.shrink(2.0));
        response.on_hover_cursor(CursorIcon::PointingHand);
    }
}

/// An on-off choice. `kind` adds that kind's shape.
pub fn chip(ui: &mut Ui, on: &mut bool, label: &str, kind: Option<Kind>) -> Response {
    let before = if kind.is_some() {
        MARKER_SIZE + 7.0
    } else {
        0.0
    };
    let size = vec2(before + width(ui, label, regular(BODY)) + 20.0, CONTROL);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let checked = *on;
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));
    let lit = ui
        .ctx()
        .animate_bool_responsive(response.id.with("on"), checked);
    let hovered = hover(ui, &response);
    let face = pressed(&response, rect);
    let fill = Color32::TRANSPARENT
        .lerp_to_gamma(RAISED, lit.max(hovered * 0.6))
        .lerp_to_gamma(RAISED_HOVER, hovered * lit);
    // A kind is on from the start, so amber is kept for choices that narrow the list.
    let edge = if kind.is_none() && checked {
        AMBER
    } else {
        LINE.lerp_to_gamma(MUTED, hovered * 0.5)
    };
    ui.painter().rect(
        face,
        CONTROL / 2.0,
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let left = face.left() + 10.0;
    if let Some(kind) = kind {
        let center = pos2(left + MARKER_SIZE / 2.0, face.center().y);
        if checked {
            paint_marker(ui.painter(), center, kind);
        } else {
            let dot = Rect::from_center_size(center, Vec2::splat(MARKER_SIZE));
            let radius = marker_radius(kind);
            let edge = Stroke::new(1.0, MUTED);
            ui.painter()
                .rect_stroke(dot, radius, edge, StrokeKind::Inside);
        }
    }
    ui.painter().text(
        pos2(left + before, face.center().y),
        Align2::LEFT_CENTER,
        label,
        regular(BODY),
        MUTED.lerp_to_gamma(TEXT, lit.max(hovered)),
    );
    focus_ring(ui, &response, rect);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Opens or closes the filters, and says how many are in use.
pub fn filters_button(ui: &mut Ui, open: &mut bool, active: usize) {
    let label = "Filters";
    let label_width = width(ui, label, regular(BODY));
    let badge = if active > 0 { 24.0 } else { 0.0 };
    let size = vec2(10.0 + label_width + badge + 26.0, CONTROL);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *open = !*open;
    }
    let expanded = *open;
    response.widget_info(|| {
        let text = if active > 0 {
            format!("{label}, {active} in use")
        } else {
            label.to_owned()
        };
        WidgetInfo::selected(Role::Button, true, expanded, text)
    });
    let hovered = hover(ui, &response);
    let face = pressed(&response, rect);
    let y = face.center().y;
    let fill = RAISED.lerp_to_gamma(RAISED_HOVER, hovered);
    ui.painter().rect_filled(face, RADIUS, fill);
    let left = pos2(face.left() + 10.0, y);
    ui.painter()
        .text(left, Align2::LEFT_CENTER, label, regular(BODY), TEXT);
    if active > 0 {
        let center = pos2(left.x + label_width + 14.0, y);
        ui.painter().circle_filled(center, 8.5, AMBER);
        let text = active.to_string();
        ui.painter()
            .text(center, Align2::CENTER_CENTER, text, bold(SMALL), ON_TILE);
    }
    let turn = ui
        .ctx()
        .animate_bool_responsive(response.id.with("open"), expanded);
    chevron(ui.painter(), pos2(face.right() - 14.0, y), turn, TEXT);
    focus_ring(ui, &response, rect);
    response.on_hover_cursor(CursorIcon::PointingHand);
}

/// Points down at 0 and up at 1.
pub fn chevron(painter: &Painter, center: Pos2, turn: f32, color: Color32) {
    let tip = 2.5 - 5.0 * turn;
    let points = [vec2(-4.0, -tip), vec2(0.0, tip), vec2(4.0, -tip)].map(|v| center + v);
    painter.line(points.to_vec(), Stroke::new(1.5, color));
}

fn marker_radius(kind: Kind) -> CornerRadius {
    CornerRadius::same(if kind == Kind::Mod { 5 } else { 0 })
}

/// Draws a kind's shape as the game does: a dot for mods and a square for the rest.
pub fn paint_marker(painter: &Painter, center: Pos2, kind: Kind) {
    let color = kind_color(kind);
    if kind == Kind::Mod {
        painter.circle_filled(center, MARKER_SIZE / 2.0, color);
    } else {
        let square = Rect::from_center_size(center, Vec2::splat(MARKER_SIZE));
        painter.rect_filled(square, 0.0, color);
    }
}

/// One letter tile. `size` is its width and height.
fn paint_tile(painter: &Painter, center: Pos2, size: f32, letter: char, fill: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let radius = size * 0.2;
    // A darker lower edge gives the tile some thickness.
    let edge = fill
        .lerp_to_gamma(INK, 0.4)
        .gamma_multiply(fill.a() as f32 / 255.0);
    painter.rect_filled(rect, radius, edge);
    let face = rect.with_max_y(rect.bottom() - (size * 0.07).max(1.0));
    painter.rect_filled(face, radius, fill);
    let font = bold((size * 0.62).round());
    let color = ON_TILE.gamma_multiply(fill.a() as f32 / 255.0);
    painter.text(face.center(), Align2::CENTER_CENTER, letter, font, color);
}

/// A word written in tiles, no wider than `max_width`.
pub fn word_tiles(ui: &mut Ui, word: &str, max_width: f32) {
    let count = word.chars().count().max(1) as f32;
    let pitch = (max_width / count).clamp(12.0, 30.0).floor();
    let (rect, response) = ui.allocate_exact_size(vec2(pitch * count, 30.0), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, word));
    for (index, letter) in word.chars().enumerate() {
        let x = rect.left() + (index as f32 + 0.5) * pitch;
        let letter = letter.to_ascii_uppercase();
        let center = pos2(x, rect.center().y);
        paint_tile(ui.painter(), center, pitch - 3.0, letter, AMBER);
    }
}

/// What a picture made of tiles says about the view it is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Art {
    /// The app's icon with empty places, waiting for letters.
    Waiting,
    /// The same, with a wave passing through.
    Working,
    /// Tiles that spell nothing.
    Nothing,
    Problem,
}

/// The rows of tiles from the app's icon, longest first.
pub fn tile_art(ui: &mut Ui, art: Art) {
    const TILE: f32 = 26.0;
    const PITCH: f32 = 31.0;
    if art == Art::Problem || art == Art::Nothing {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
        let (letter, fill) = if art == Art::Problem {
            ('!', CORAL)
        } else {
            ('?', CREAM_DIM)
        };
        paint_tile(ui.painter(), rect.center(), 48.0, letter, fill);
        return;
    }
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(3.0 * PITCH), Sense::hover());
    for row in 0..3 {
        for column in 0..3 - row {
            let offset = vec2(column as f32 + 0.5, row as f32 + 0.5) * PITCH;
            let tile = Rect::from_center_size(rect.min + offset, Vec2::splat(TILE));
            if art == Art::Working {
                let color = if row == 0 { AMBER } else { CREAM };
                let strength = 0.2 + 0.8 * theme::wave(ui.ctx(), row + column);
                ui.painter()
                    .rect_filled(tile, 5, color.gamma_multiply(strength));
            } else {
                let edge = if row == 0 { AMBER } else { CREAM_DIM };
                let edge = Stroke::new(1.5, edge);
                ui.painter()
                    .rect(tile, 5, SURFACE, edge, StrokeKind::Inside);
            }
        }
    }
}

/// How the hand is to be shown.
pub struct HandLook<'a> {
    /// The word whose letters to pick out.
    pub word: Option<&'a str>,
    pub scanning: bool,
    /// When the last scan's letters arrived.
    pub since: f64,
}

/// Which letters of the hand spell `word`.
pub fn letters_used(hand: &str, word: &str) -> Vec<bool> {
    let mut wanted: Vec<char> = word.chars().map(|c| c.to_ascii_uppercase()).collect();
    hand.chars()
        .map(|letter| {
            let letter = letter.to_ascii_uppercase();
            let found = wanted.iter().position(|&c| c == letter);
            found.map(|at| wanted.swap_remove(at)).is_some()
        })
        .collect()
}

/// The hand as letter tiles that can be typed in like any text field. The text field works as
/// usual but draws nothing itself: tiles, cursor and selection are drawn here in its place.
pub fn hand_field(ui: &mut Ui, hand: &mut String, look: &HandLook) -> Response {
    const HEIGHT: f32 = 56.0;
    const PADDING: f32 = 10.0;
    const LARGEST: f32 = 42.0;
    /// Smaller tiles are hard to read. The field scrolls instead.
    const SMALLEST: f32 = 24.0;

    let (outer, _) = ui.allocate_exact_size(vec2(ui.available_width(), HEIGHT), Sense::hover());
    let inner = outer.shrink2(vec2(PADDING, 0.0));
    let count = hand.chars().count().max(1) as f32;
    let pitch = (inner.width() / count).clamp(SMALLEST, LARGEST).floor();
    let font = bold(((pitch - 4.0) * 0.62).round());

    let field_font = font.clone();
    let mut layouter = move |ui: &Ui, text: &dyn egui::TextBuffer, _wrap_width: f32| {
        hand_layout(ui, text.as_str(), &field_font, pitch)
    };
    let mut field = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    field.visuals_mut().text_cursor.stroke = Stroke::NONE;
    // Blinking would redraw the window twice a second for a cursor that is not shown.
    field.visuals_mut().text_cursor.blink = false;
    field.visuals_mut().selection.bg_fill = Color32::TRANSPARENT;
    let background = ui.painter().add(egui::Shape::Noop);
    let hint = if look.scanning {
        ""
    } else {
        "Scan or type your hand"
    };
    let output = TextEdit::singleline(hand)
        .id_salt("hand")
        .hint_text(egui::RichText::new(hint).font(regular(theme::WORD)))
        .font(font)
        .frame(egui::Frame::NONE)
        .layouter(&mut layouter)
        .align(Align2::LEFT_CENTER)
        .min_size(vec2(inner.width(), HEIGHT))
        .desired_width(inner.width())
        .show(&mut field);
    let response = output.response.response;

    let focused = response.has_focus();
    let lit = ui.ctx().animate_bool_responsive(response.id, focused);
    let hovered = hover_only(ui, &response);
    let edge = LINE
        .lerp_to_gamma(MUTED, hovered * 0.6)
        .lerp_to_gamma(AMBER, lit);
    let shape = egui::epaint::RectShape::new(
        outer,
        RADIUS + 4,
        INK,
        Stroke::new(1.0 + 0.5 * lit, edge),
        StrokeKind::Inside,
    );
    ui.painter().set(background, shape);

    let painter = ui
        .painter()
        .with_clip_rect(outer.shrink(2.0).intersect(ui.clip_rect()));
    let y = outer.center().y;
    let place = |index: usize| {
        // The field moves its text to the left when there are too many letters.
        let start = if hand.is_empty() {
            inner.left()
        } else {
            output.galley_pos.x
        };
        start + index as f32 * pitch
    };
    let chosen = output.cursor_range.map(|range| {
        let range = range.as_sorted_char_range();
        usize::from(range.start)..usize::from(range.end)
    });

    if hand.is_empty() && look.scanning {
        for index in 0..7 {
            let strength = 0.15 + 0.35 * theme::wave(ui.ctx(), index);
            let center = pos2(place(index) + pitch / 2.0, y);
            let tile = Rect::from_center_size(center, Vec2::splat(pitch - 4.0));
            painter.rect_filled(tile, 7, CREAM.gamma_multiply(strength));
        }
    }
    let used = look.word.map(|word| letters_used(hand, word));
    for (index, letter) in hand.chars().enumerate() {
        let id = response.id.with(("tile", index));
        let is_used = used.as_ref().is_some_and(|used| used[index]);
        let lit = ui.ctx().animate_bool_responsive(id.with("lit"), is_used);
        let dim = used.is_some() && !is_used;
        let dim = ui.ctx().animate_bool_responsive(id.with("dim"), dim);
        let arrived = theme::entrance(ui.ctx(), look.since, index as f32 * 0.025);
        // A letter that a word uses rises a little out of the row.
        let center = pos2(
            place(index) + pitch / 2.0,
            y - 3.0 * lit + 10.0 * (1.0 - arrived),
        );
        if !letter.is_ascii_alphabetic() && letter != UNSURE {
            painter.text(center, Align2::CENTER_CENTER, letter, regular(BODY), MUTED);
            continue;
        }
        let mut fill = if letter == UNSURE { CORAL } else { CREAM };
        fill = fill.lerp_to_gamma(CREAM_DIM, dim).lerp_to_gamma(AMBER, lit);
        if look.scanning {
            let strength = 0.55 + 0.45 * theme::wave(ui.ctx(), index);
            fill = fill.gamma_multiply(strength);
        }
        let size = (pitch - 4.0) * (0.7 + 0.3 * arrived);
        let letter = letter.to_ascii_uppercase();
        paint_tile(&painter, center, size, letter, fill.gamma_multiply(arrived));
        if chosen.as_ref().is_some_and(|range| range.contains(&index)) {
            let tile = Rect::from_center_size(center, Vec2::splat(size + 3.0));
            painter.rect_stroke(tile, 8, Stroke::new(2.0, AMBER), StrokeKind::Middle);
        }
    }
    if focused && let Some(range) = output.cursor_range {
        let gap = if hand.is_empty() { 3.0 } else { 0.0 };
        let x = place(usize::from(range.primary.index)) - gap;
        painter.vline(x, y - 17.0..=y + 17.0, Stroke::new(2.0, AMBER));
    }
    response
}

/// Like [`hover`], without counting the keyboard focus.
fn hover_only(ui: &Ui, response: &Response) -> f32 {
    ui.ctx()
        .animate_bool_responsive(response.id.with("hover"), response.hovered())
}

/// Gives each letter the same width, so that the field's idea of where letters are matches the
/// tiles. The text itself is invisible.
fn hand_layout(ui: &Ui, text: &str, font: &FontId, pitch: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob {
        break_on_newline: false,
        keep_trailing_whitespace: true,
        ..Default::default()
    };
    job.wrap.max_width = f32::INFINITY;
    let format = TextFormat::simple(font.clone(), Color32::TRANSPARENT);
    ui.fonts_mut(|fonts| {
        let mut before = 0.0;
        for letter in text.chars() {
            let side = (pitch - fonts.glyph_width(font, letter)) / 2.0;
            job.append(
                letter.encode_utf8(&mut [0; 4]),
                before + side,
                format.clone(),
            );
            before = side;
        }
        fonts.layout_job(job)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_uses_each_letter_of_the_hand_once() {
        let used = |hand, word| -> String {
            let used = letters_used(hand, word);
            used.iter().map(|&u| if u { 'x' } else { '.' }).collect()
        };
        assert_eq!(used("RETAINS", "tar"), "x.xx...");
        assert_eq!(used("goonso", "goon"), "xxxx..");
        assert_eq!(used("C?T", "cat"), "x.x");
        assert_eq!(used("", "cat"), "");
    }
}
