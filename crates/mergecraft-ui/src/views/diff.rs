//! A virtualised diff, unified or side by side, with wrapped lines and line and hunk staging.

use std::sync::Arc;

use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{
    Align, Align2, Color32, CursorIcon, FontId, Galley, Layout, Pos2, Rect, Sense, Stroke, Ui,
    Vec2, vec2,
};
use mergecraft_core::model::DiffLine;

use super::widgets::{
    accent, bar, btn, danger, fill, hline, paint_text, placeholder, region, scroll, segmented,
    split_x, text, warning,
};
use super::{Cx, icon};
use crate::actions::MenuRequest;
use crate::app::{DIFF_HUNK_HEIGHT, DIFF_ROW_HEIGHT, DiffPane, DiffRow, Message, PaneKey};
use crate::i18n::{tr, trf};
use crate::logic::plural;
use crate::theme::{CODE_SIZE, Look};

const NUMBER_WIDTH: f32 = 46.0;
const SIGN_WIDTH: f32 = 14.0;
const SPLIT_BAR: f32 = 3.0;
const TEXT_MARGIN: f32 = 12.0;
const OVERSCAN: usize = 6;
const TAB_WIDTH: usize = 4;

/// Columns a line takes up: tabs are wider, and so are East Asian characters.
fn columns(line: &str) -> usize {
    line.chars()
        .map(|c| match c {
            '\t' => TAB_WIDTH,
            '\u{2e80}'..='\u{9fff}'
            | '\u{ac00}'..='\u{d7a3}'
            | '\u{f900}'..='\u{faff}'
            | '\u{ff00}'..='\u{ffef}' => 2,
            _ => 1,
        })
        .sum()
}

fn row_height(row: &DiffRow) -> f32 {
    match row {
        DiffRow::Hunk(_) => DIFF_HUNK_HEIGHT,
        DiffRow::Line(..) | DiffRow::Split(..) => DIFF_ROW_HEIGHT,
    }
}

/// Where each row starts, plus the total at the end. Lines don't wrap, so only the rows
/// matter; it's kept until they change, as it covers the whole diff.
fn with_tops<R>(pane: &DiffPane, use_tops: impl FnOnce(&[f32]) -> R) -> R {
    let mut cache = pane.layout.borrow_mut();
    if cache.0 < 0.0 || cache.1 != pane.rows.len() {
        cache.2.clear();
        let mut top = 0.0;
        for row in &pane.rows {
            cache.2.push(top);
            top += row_height(row);
        }
        cache.2.push(top);
        cache.0 = 0.0;
        cache.1 = pane.rows.len();
    }
    use_tops(&cache.2)
}

/// The widest line, in columns: the diff scrolls sideways to show it.
fn widest(pane: &DiffPane) -> usize {
    if let Some(known) = pane.max_cols.get() {
        return known;
    }
    let widest = pane.diff.as_ref().map_or(0, |diff| {
        diff.hunks
            .iter()
            .flat_map(|hunk| &hunk.lines)
            .map(|line| columns(&line.text))
            .max()
            .unwrap_or(0)
    });
    pane.max_cols.set(Some(widest));
    widest
}

/// The first row to draw for a scroll position.
fn first_visible(tops: &[f32], offset: f32) -> usize {
    tops.partition_point(|top| *top <= offset).saturating_sub(1)
}

fn line_background(look: &Look, tag: char, selected: bool) -> Option<Color32> {
    let c = &look.c;
    if selected {
        return Some(c.diff_selected);
    }
    match tag {
        '+' => Some(c.diff_add_bg),
        '-' => Some(c.diff_del_bg),
        _ => None,
    }
}

/// The text of a line laid out in the given width, in colour when highlighting has finished.
fn code(
    ui: &Ui,
    look: &Look,
    pane: &DiffPane,
    hunk: usize,
    index: usize,
    line: &DiffLine,
    wants_marks: bool,
) -> Arc<Galley> {
    let font = FontId::monospace(CODE_SIZE);
    let format = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        line_height: Some(DIFF_ROW_HEIGHT),
        ..TextFormat::default()
    };
    let mut job = LayoutJob {
        wrap: TextWrapping::no_max_width(),
        ..LayoutJob::default()
    };
    if line.t == '\\' {
        job.append(&line.text, 0.0, format(look.c.text_muted));
        return ui.painter().layout_job(job);
    }
    let plain = [(look.c.text, 0..line.text.len())];
    let highlights = pane.highlights.as_ref();
    let runs = highlights
        .and_then(|all| all.get(&(hunk, index)))
        .map_or(&plain[..], Vec::as_slice);
    // The words that changed get a stronger tint behind them.
    let marks = (matches!(line.t, '+' | '-') && wants_marks)
        .then(|| pane.word_marks(hunk))
        .and_then(|all| all.get(&index).cloned())
        .unwrap_or_default();
    let mark = if line.t == '+' {
        look.c.diff_add_mark
    } else {
        look.c.diff_del_mark
    };
    for (color, range) in runs {
        for (piece, marked) in split_at_marks(range.clone(), &marks) {
            if let Some(text) = line.text.get(piece) {
                let mut format = format(*color);
                if marked {
                    format.background = mark;
                }
                job.append(&expand_tabs(text), 0.0, format);
            }
        }
    }
    ui.painter().layout_job(job)
}

/// `range` cut where marks begin and end, each piece with whether it is marked.
fn split_at_marks(
    range: std::ops::Range<usize>,
    marks: &[std::ops::Range<usize>],
) -> Vec<(std::ops::Range<usize>, bool)> {
    let mut pieces = Vec::new();
    let mut at = range.start;
    for mark in marks {
        let (start, end) = (mark.start.max(at), mark.end.min(range.end));
        if start >= end {
            continue;
        }
        if at < start {
            pieces.push((at..start, false));
        }
        pieces.push((start..end, true));
        at = end;
    }
    if at < range.end {
        pieces.push((at..range.end, false));
    }
    pieces
}

/// The text with its tabs as spaces; most lines have none and aren't copied. The diff keeps
/// its tabs, as staging lines needs the text as git gave it.
fn expand_tabs(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\t') {
        std::borrow::Cow::Owned(text.replace('\t', &" ".repeat(TAB_WIDTH)))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

fn number(painter: &egui::Painter, look: &Look, right: f32, top: f32, value: Option<u32>) {
    if let Some(value) = value {
        painter.text(
            Pos2::new(right, top + DIFF_ROW_HEIGHT / 2.0),
            Align2::RIGHT_CENTER,
            value,
            FontId::monospace(CODE_SIZE),
            look.c.text_faint,
        );
    }
}

struct Lines<'a> {
    cx: &'a Cx<'a>,
    pane: &'a DiffPane,
    key: PaneKey,
    selectable: bool,
    mode: Option<&'static str>,
}

impl Lines<'_> {
    fn line(&self, hunk: usize, index: usize) -> &DiffLine {
        &self.pane.diff.as_ref().expect("rows imply a diff").hunks[hunk].lines[index]
    }

    /// `side` tells apart the halves of a split diff, which can show the same line.
    fn click(&self, ui: &mut Ui, rect: Rect, hunk: usize, index: usize, tag: char, side: u8) {
        let pickable = self.selectable && matches!(tag, '+' | '-');
        let response = ui.interact(
            rect,
            ui.scope_id().with(("line", hunk, index, side)),
            Sense::click(),
        );
        if pickable && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if pickable && response.clicked() {
            self.cx
                .send(Message::DiffLineClicked(self.key, hunk, index));
        }
        if response.secondary_clicked() {
            self.menu(hunk, Some(index));
        }
    }

    /// The right-click menu of a line, or of a hunk header when `line` is `None`.
    fn menu(&self, hunk: usize, line: Option<usize>) {
        self.cx.send(Message::OpenMenu(MenuRequest::Diff {
            key: self.key,
            hunk,
            line,
            mode: self.mode,
            lines: self.selectable,
        }));
    }

    fn unified(&self, ui: &mut Ui, rect: Rect, hunk: usize, index: usize) {
        let look = self.cx.look();
        let line = self.line(hunk, index);
        let background =
            line_background(look, line.t, self.pane.selection.contains(&(hunk, index)));
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if let Some(background) = background {
            painter.rect_filled(rect, 0.0, background);
        }
        number(
            &painter,
            look,
            rect.left() + NUMBER_WIDTH - 8.0,
            rect.top(),
            line.old,
        );
        number(
            &painter,
            look,
            rect.left() + NUMBER_WIDTH * 2.0 - 8.0,
            rect.top(),
            line.new,
        );
        let sign = if line.t == '\\' { ' ' } else { line.t };
        painter.text(
            Pos2::new(
                rect.left() + NUMBER_WIDTH * 2.0,
                rect.top() + DIFF_ROW_HEIGHT / 2.0,
            ),
            Align2::LEFT_CENTER,
            sign,
            FontId::monospace(CODE_SIZE),
            look.c.text_muted,
        );
        let left = rect.left() + NUMBER_WIDTH * 2.0 + SIGN_WIDTH;
        let galley = code(
            ui,
            look,
            self.pane,
            hunk,
            index,
            line,
            self.cx.app.settings.diff.word_marks,
        );
        painter.galley(Pos2::new(left, rect.top()), galley, look.c.text);
        self.click(ui, rect, hunk, index, line.t, 0);
    }

    fn half(&self, ui: &mut Ui, rect: Rect, hunk: usize, index: Option<usize>, left: bool) {
        let look = self.cx.look();
        let c = &look.c;
        let Some(index) = index else {
            fill(ui, rect, c.diff_filler);
            return;
        };
        let line = self.line(hunk, index);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        if let Some(background) =
            line_background(look, line.t, self.pane.selection.contains(&(hunk, index)))
        {
            painter.rect_filled(rect, 0.0, background);
        }
        number(
            &painter,
            look,
            rect.left() + NUMBER_WIDTH - 8.0,
            rect.top(),
            if left { line.old } else { line.new },
        );
        let bar = match line.t {
            '+' => Some(c.diff_add_text),
            '-' => Some(c.diff_del_text),
            _ => None,
        };
        if let Some(bar) = bar {
            painter.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left() + NUMBER_WIDTH, rect.top()),
                    vec2(SPLIT_BAR, rect.height()),
                ),
                0.0,
                bar,
            );
        }
        let text_left = rect.left() + NUMBER_WIDTH + SPLIT_BAR + 6.0;
        let galley = code(
            ui,
            look,
            self.pane,
            hunk,
            index,
            line,
            self.cx.app.settings.diff.word_marks,
        );
        painter.galley(Pos2::new(text_left, rect.top()), galley, c.text);
        self.click(ui, rect, hunk, index, line.t, if left { 1 } else { 2 });
    }

    #[allow(clippy::too_many_arguments)]
    fn hunk_header(
        &self,
        ui: &mut Ui,
        rect: Rect,
        visible_right: f32,
        index: usize,
        stage_mode: Option<&'static str>,
        show_title: bool,
        show_buttons: bool,
    ) {
        let look = self.cx.look();
        let c = &look.c;
        let hunk = &self.pane.diff.as_ref().expect("rows imply a diff").hunks[index];
        fill(ui, rect, c.diff_hunk_bg);
        // Before the buttons, so they stay on top of it.
        let side = (show_title, show_buttons);
        let header = ui.interact(
            rect,
            ui.scope_id().with(("hunk", index, side)),
            Sense::click(),
        );
        if header.secondary_clicked() {
            self.menu(index, None);
        }
        ui.painter()
            .hline(rect.x_range(), rect.top() + 0.5, Stroke::new(1.0, c.border));
        ui.painter().hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, c.border),
        );
        let title = format!(
            "@@ -{},{} +{},{} @@",
            hunk.old_start, hunk.old_lines, hunk.new_start, hunk.new_lines
        );
        let mid = rect.center().y;
        let count = self.pane.selected_in(index).len();
        let lines = plural(count, "line");
        let name = |verb: &str| match (verb, count > 0) {
            ("Stage", true) => trf("Stage {lines}", &[("lines", &lines)]),
            ("Discard", true) => trf("Discard {lines}", &[("lines", &lines)]),
            ("Stash", true) => trf("Stash {lines}", &[("lines", &lines)]),
            ("Revert", true) => trf("Revert {lines}", &[("lines", &lines)]),
            (_, true) => trf("Unstage {lines}", &[("lines", &lines)]),
            ("Stage", false) => tr("Stage hunk").to_owned(),
            ("Discard", false) => tr("Discard hunk").to_owned(),
            ("Stash", false) => tr("Stash hunk").to_owned(),
            ("Revert", false) => tr("Revert hunk").to_owned(),
            (_, false) => tr("Unstage hunk").to_owned(),
        };
        // The buttons first: the title then stops where they start, rather than showing
        // through the gaps between them.
        let mut title_right = rect.right();
        if let Some(mode) = stage_mode.filter(|_| show_buttons) {
            let slot = Rect::from_min_max(
                Pos2::new((visible_right - 560.0).max(rect.left()), rect.top() + 4.0),
                Pos2::new(visible_right - 10.0, rect.bottom() - 4.0),
            );
            title_right = region(ui, slot, |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if mode == "stage" {
                        if accent(ui, look, &name("Stage"), true) {
                            self.cx.send(Message::HunkAction(index, "stage"));
                        }
                        if danger(ui, look, &name("Discard"), true) {
                            self.cx.send(Message::HunkAction(index, "discard"));
                        }
                        if btn(ui, look, &name("Stash"), true) {
                            self.cx.send(Message::HunkAction(index, "stash"));
                        }
                    } else if mode == "revert" {
                        if warning(ui, look, &name("Revert"), true) {
                            self.cx.send(Message::HunkRevert(index));
                        }
                    } else if warning(ui, look, &name("Unstage"), true) {
                        self.cx.send(Message::HunkAction(index, "unstage"));
                    }
                    // Right to left: the cursor is just left of the last button.
                    ui.cursor().max.x - 2.0
                })
                .inner
            });
        }
        if show_title {
            let clip = Rect::from_min_max(rect.min, Pos2::new(title_right, rect.max.y));
            let painter = ui.painter().with_clip_rect(clip.intersect(ui.clip_rect()));
            let mut x = rect.left() + 10.0;
            x += paint_text(
                &painter,
                Pos2::new(x, mid),
                &title,
                look.mono(12.0),
                c.text_muted,
            ) + 6.0;
            paint_text(
                &painter,
                Pos2::new(x, mid),
                &hunk.context,
                look.mono(12.0),
                c.text,
            );
        }
    }
}

/// `stage_mode`: `None` is read-only, otherwise "stage" or "unstage". `actions` are extra header buttons.
#[allow(clippy::too_many_arguments)]
pub fn view(
    ui: &mut Ui,
    cx: &Cx,
    pane: &DiffPane,
    key: PaneKey,
    stage_mode: Option<&'static str>,
    empty: &str,
    actions: Option<&dyn Fn(&mut Ui)>,
    available_width: f32,
) {
    let look = cx.look();
    let c = &look.c;
    fill(ui, ui.max_rect(), c.bg);
    if pane.loading {
        placeholder(ui, look, "Loading diff…");
        return;
    }
    let Some(diff) = &pane.diff else {
        placeholder(ui, look, empty);
        return;
    };
    let (added, removed) = pane.stats;
    let title = match (&diff.old_path, &diff.new_path) {
        (Some(old), Some(new)) if old != new => format!("{old} → {new}"),
        (_, Some(new)) => new.clone(),
        (Some(old), None) => old.clone(),
        _ => String::new(),
    };
    let split = cx.app.settings.diff.split;
    bar(ui, 35.0, c.panel, 12.0, |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        icon::icon(ui, "file", 14.0, c.text_muted);
        let reserve = if actions.is_some() { 472.0 } else { 272.0 };
        ui.scope(|ui| {
            ui.set_max_width((available_width - reserve).max(80.0));
            text(ui, title, 13.0, c.text);
        });
        ui.spacing_mut().item_spacing.x = 4.0;
        if !diff.binary {
            super::widgets::mono(ui, format!("+{added}"), 12.0, c.diff_add_text);
            super::widgets::mono(ui, format!("−{removed}"), 12.0, c.diff_del_text);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // How lines are shown means nothing for a file without lines.
            if diff.binary {
                if let Some(actions) = actions {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    actions(ui);
                }
                return;
            }
            if let Some(chosen) = segmented(ui, look, ["Unified", "Split"], usize::from(split)) {
                cx.send(Message::SetSplit(chosen == 1));
            }
            ui.spacing_mut().item_spacing.x = 0.0;
            if split {
                let on = cx.app.settings.diff.sync_scroll;
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                if on {
                    ui.painter().rect_filled(rect, 6.0, c.accent_soft);
                }
                super::widgets::icon_in(ui, look, &response, rect, "link", 14.0, true);
                let tip = if on {
                    "Both sides scroll together: click to scroll each on its own"
                } else {
                    "Each side scrolls on its own: click to scroll both together"
                };
                if response.on_hover_text(tr(tip)).clicked() {
                    cx.send(Message::SetSyncScroll(!on));
                }
            }
            if crate::logic::hides_lines(&diff.hunks, pane.context) {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                super::widgets::icon_in(ui, look, &response, rect, "unfold", 14.0, true);
                if response
                    .on_hover_text(tr("Show more unchanged lines"))
                    .clicked()
                {
                    cx.send(Message::DiffMore(key));
                }
            }
            for (forward, name, id, tip) in [
                (true, "arrow-down", "diff.next", "Next change"),
                (false, "arrow-up", "diff.previous", "Previous change"),
            ] {
                let (rect, response) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::click());
                super::widgets::icon_in(ui, look, &response, rect, name, 14.0, true);
                let tip = match cx.app.shortcut(id) {
                    Some(chord) => trf(
                        "{command} ({key})",
                        &[
                            ("command", tr(tip)),
                            ("key", &chord.display(craft_keymap::Platform::current())),
                        ],
                    ),
                    None => tr(tip).to_owned(),
                };
                if response.on_hover_text(tip).clicked() {
                    cx.send(Message::NextChange(forward));
                }
            }
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(actions) = actions {
                ui.spacing_mut().item_spacing.x = 6.0;
                actions(ui);
            }
        });
    });
    hline(ui, look);
    if diff.binary {
        let path = diff.new_path.as_deref().or(diff.old_path.as_deref());
        if path.is_some_and(crate::picture::is_picture) {
            super::picture::view(ui, cx, pane, key);
            return;
        }
        placeholder(ui, look, "Binary file — no text diff available");
        return;
    }
    if diff.hunks.is_empty() {
        placeholder(ui, look, "No content changes (mode or rename only)");
        return;
    }

    // Line staging can't work while the diff leaves whitespace or blank lines out: it wouldn't
    // match the file. A commit's lines are only taken back for a file it modified.
    let revert = stage_mode == Some("revert");
    let stage_mode = stage_mode.filter(|_| !revert || diff.status == "M");
    let selectable =
        stage_mode.is_some() && cx.app.settings.diff.options().exact() && diff.status != "?";
    let shown_mode = stage_mode.filter(|_| selectable);
    let note = if selectable && stage_mode == Some("revert") {
        Some(tr(
            "Click lines to select them (Shift+click for a range), then revert just those lines in the working tree.",
        ))
    } else if selectable {
        Some(tr(
            "Click lines to select them (Shift+click for a range), then stage or discard just those lines.",
        ))
    } else if revert {
        stage_mode.map(|_| {
            tr("Reverting lines is disabled while the diff leaves whitespace or blank lines out.")
        })
    } else if stage_mode.is_some() {
        Some(if diff.status == "?" {
            tr("Untracked file: stage the whole file to include it.")
        } else {
            tr("Line staging is disabled while the diff leaves whitespace or blank lines out.")
        })
    } else {
        None
    };
    let lines = Lines {
        cx,
        pane,
        key,
        selectable,
        mode: stage_mode,
    };
    let repo = cx
        .app
        .current()
        .map(|tab| tab.path.as_str())
        .unwrap_or_default();
    let longest = with_tops(pane, |tops| tops.last().copied().unwrap_or(0.0));
    // A position past the end would bounce back, showing nothing on the way.
    let requested = pane
        .scroll_to
        .take()
        .map(|offset| offset.clamp(0.0, (longest - pane.viewport.y).max(0.0)));
    let text = widest(pane) as f32 * look.char_width;
    let body = ui.available_rect_before_wrap();
    // Side by side, each side is a pane of its own with its own sideways scroll bar; they
    // scroll together unless the user turned that off. Jumps move both.
    let synced = split && cx.app.settings.diff.sync_scroll;
    let panes: Vec<(Side, Rect)> = if split {
        let (left, right) = split_x(body, (body.width() / 2.0).floor());
        vec![(Side::Left, left), (Side::Right, right)]
    } else {
        vec![(Side::Whole, body)]
    };
    let mut reported: Vec<(f32, Vec2)> = Vec::new();
    let mut sideways: Vec<f32> = Vec::new();
    for (side, rect) in panes {
        region(ui, rect, |ui| {
            // The same floating bars as the history list: they show when the pointer comes near.
            let mut area = scroll(("diff", repo, key as u8, side as u8)).scroll([true, true]);
            if let Some(offset) = requested.or(synced.then_some(pane.offset)) {
                area = area.vertical_scroll_offset(offset);
            }
            if synced {
                area = area.horizontal_scroll_offset(pane.hscroll.get());
            }
            let output = area.show_viewport(ui, |ui, viewport| {
                let origin = ui.max_rect().min;
                // As wide as the longest line needs, and at least as wide as the pane.
                let needed = match side {
                    Side::Whole => NUMBER_WIDTH * 2.0 + SIGN_WIDTH + text + TEXT_MARGIN,
                    _ => NUMBER_WIDTH + SPLIT_BAR + 6.0 + text + TEXT_MARGIN,
                };
                let width = needed.max(viewport.width());
                let seen = origin.x + viewport.min.x;
                ui.set_width(width);
                with_tops(pane, |tops| {
                    let total = tops.last().copied().unwrap_or(0.0);
                    let extra = if diff.truncated { 70.0 } else { 0.0 }
                        + if note.is_some() { 34.0 } else { 0.0 };
                    ui.set_height(total + extra);
                    let rows = pane.rows.len();
                    let first = first_visible(tops, viewport.min.y)
                        .saturating_sub(OVERSCAN)
                        .min(rows);
                    let end =
                        (tops.partition_point(|top| *top < viewport.max.y) + OVERSCAN).min(rows);
                    for index in first..end {
                        let rect = Rect::from_min_max(
                            origin + vec2(0.0, tops[index]),
                            origin + vec2(width, tops[index + 1]),
                        );
                        match pane.rows[index] {
                            DiffRow::Hunk(hunk) => lines.hunk_header(
                                ui,
                                rect,
                                origin.x + viewport.max.x,
                                hunk,
                                shown_mode,
                                side != Side::Right,
                                side != Side::Left,
                            ),
                            DiffRow::Line(hunk, line) => lines.unified(ui, rect, hunk, line),
                            DiffRow::Split(hunk, left, right) => match side {
                                Side::Right => lines.half(ui, rect, hunk, right, false),
                                _ => lines.half(ui, rect, hunk, left, true),
                            },
                        }
                    }
                    if side == Side::Right {
                        return;
                    }
                    let mut y = origin.y + total;
                    if diff.truncated {
                        ui.painter().text(
                            Pos2::new(seen + viewport.width() / 2.0, y + 35.0),
                            Align2::CENTER_CENTER,
                            tr("Diff truncated — the file is too large to show completely."),
                            look.ui(13.0),
                            c.text_muted,
                        );
                        y += 70.0;
                    }
                    if let Some(note) = note {
                        paint_text(
                            ui.painter(),
                            Pos2::new(seen + 12.0, y + 17.0),
                            note,
                            look.ui(12.0),
                            c.text_muted,
                        );
                    }
                });
            });
            super::widgets::scroll_shadows(ui, cx.look(), &output);
            sideways.push(output.state.clamped_offset().x);
            reported.push((
                output.state.clamped_offset().y,
                Vec2::new(output.inner_rect.width(), output.inner_rect.height()),
            ));
        });
    }
    // Whichever side was scrolled sideways leads, and the other follows on the next frame.
    if synced
        && let Some(moved) = sideways
            .iter()
            .copied()
            .find(|x| (x - pane.hscroll.get()).abs() > 0.5)
    {
        pane.hscroll.set(moved);
        ui.ctx().request_repaint();
    }
    // Whichever side was scrolled up or down leads; on their own, the left side is the one
    // the pane keeps.
    let (offset, mut size) = reported
        .iter()
        .copied()
        .find(|(offset, _)| synced && (offset - pane.offset).abs() > 0.5)
        .or_else(|| reported.first().copied())
        .unwrap_or((pane.offset, pane.viewport));
    if split {
        size.x = body.width();
    }
    if (offset - pane.offset).abs() > 0.5 || (size - pane.viewport).abs().max_elem() > 0.5 {
        cx.send(Message::DiffScrolled(key, offset, size));
    }
}

/// The part of a diff a scroll area shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Whole,
    Left,
    Right,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_run_where_the_marks_are() {
        assert_eq!(
            super::split_at_marks(0..10, &[2..4, 8..12]),
            [(0..2, false), (2..4, true), (4..8, false), (8..10, true)]
        );
        let before = vec![0..2, 3..4];
        assert_eq!(super::split_at_marks(5..7, &before), [(5..7, false)]);
    }

    #[test]
    fn counts_columns_like_the_screen_does() {
        assert_eq!(columns("abc"), 3);
        assert_eq!(columns("\tx"), 5);
        assert_eq!(columns("日本"), 4);
    }

    #[test]
    fn finds_the_row_at_a_scroll_position() {
        let tops = [0.0, 33.0, 53.0, 93.0, 126.0, 146.0];
        assert_eq!(first_visible(&tops, 0.0), 0);
        assert_eq!(first_visible(&tops, 32.0), 0);
        assert_eq!(first_visible(&tops, 33.0), 1);
        assert_eq!(first_visible(&tops, 60.0), 2);
        assert_eq!(first_visible(&tops, 10_000.0), 5);
    }
}
