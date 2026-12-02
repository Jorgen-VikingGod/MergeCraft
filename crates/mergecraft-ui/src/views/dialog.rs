//! MergeCraft's dialogs on craft-ui's dialog shell, as the other Craft apps draw theirs: a title
//! row that moves the dialog and has a small close button, the body, and the buttons in a footer.
//!
//! The shell's open state is a copy made each frame, so `App` stays the one that decides whether
//! a dialog is open: a close comes back as an [`Answer`] for the caller to turn into a `Message`.

use craft_ui::contract::overlay::{OverlayFit, ViewportShare};
use craft_ui::contract::{Bind, Props as _, ShowContainer as _};
use craft_ui::dialog::Dialog;
use craft_ui::runtime::overlay::CloseReason;
use craft_ui::sections::{DialogRole, FooterButton};
use egui::{Id, LayerId, Order, Ui};

use super::Cx;
use crate::app::Message;

/// What the user did with a dialog in this frame.
pub(super) enum Answer {
    /// Nothing: it stays open.
    Open,
    /// The footer button at this index (in the order given) was clicked.
    Picked(usize),
    /// The close button in the title row.
    Closed,
}

/// A button of a dialog's footer; `role` decides its look and its place in the platform's order.
pub(super) fn button(label: impl Into<String>, role: DialogRole, enabled: bool) -> FooterButton {
    FooterButton::new(label.into(), role).enabled(enabled)
}

/// Shows a modal dialog titled `title` (already translated) with `buttons` in its footer.
pub(super) fn modal(
    ui: &mut Ui,
    cx: &Cx,
    key: &str,
    title: &str,
    buttons: Vec<FooterButton>,
    body: impl FnMut(&mut Ui),
) -> Answer {
    show(ui, cx, Shell::new(key, title, buttons), body)
}

/// What a dialog has besides its body.
pub(super) struct Shell<'s> {
    key: &'s str,
    title: &'s str,
    buttons: Vec<FooterButton>,
    footer: Option<&'s mut dyn FnMut(&mut Ui)>,
    large: bool,
}

impl<'s> Shell<'s> {
    /// A dialog titled `title` (already translated) with `buttons` in its footer; `key` tells it
    /// apart from the others.
    pub(super) fn new(key: &'s str, title: &'s str, buttons: Vec<FooterButton>) -> Self {
        Self {
            key,
            title,
            buttons,
            footer: None,
            large: false,
        }
    }

    /// Content at the start of the footer's line, before the buttons (a check box, a note).
    pub(super) fn footer(mut self, content: &'s mut dyn FnMut(&mut Ui)) -> Self {
        self.footer = Some(content);
        self
    }

    /// A tool that fills nearly the whole window. It sizes its body itself and scrolls inside
    /// it, so the shell neither caps it at the size of a dialog nor scrolls it.
    pub(super) fn large(mut self) -> Self {
        self.large = true;
        self
    }
}

/// Shows the dialog `shell` describes, with `body` inside.
///
/// The shell takes Escape before the window sees it. It goes on to `App::key` as the key it is,
/// which decides as for every Escape: it stops recording a shortcut first, closes the form above
/// a dialog first, and so on. A dropdown open in the dialog closes before that.
pub(super) fn show(ui: &mut Ui, cx: &Cx, shell: Shell, mut body: impl FnMut(&mut Ui)) -> Answer {
    let Shell {
        key,
        title,
        buttons,
        footer,
        large,
    } = shell;
    // The window behind dims, as it did behind MergeCraft's dialogs before: on a layer between
    // the window's content and the dialog's.
    let backdrop = LayerId::new(Order::Middle, Id::unique(("mergecraft.backdrop", key)));
    ui.ctx()
        .layer_painter(backdrop)
        .rect_filled(ui.ctx().content_rect(), 0.0, cx.c().backdrop);
    // Whether a dropdown was open in the body as this frame began: it may close itself on the
    // Escape the shell reports.
    let dropdown = egui::Popup::is_any_open(ui.ctx());
    let mark = cx.mark();
    let mut open = true;
    let mut dialog = Dialog::new(title.to_owned())
        .id(Id::unique(("mergecraft.dialog", key)))
        .opened(Bind::bound(&mut open))
        .buttons(buttons);
    if let Some(footer) = footer {
        // It runs after the body in each run, so the body's rollback forgets its messages too.
        dialog = dialog.footer(move |ui, _| footer(ui));
    }
    if large {
        dialog = dialog.overlay(|overlay| {
            overlay
                .fit(OverlayFit::ContentCapped(ViewportShare::new(1.0, 1.0)))
                .body_scroll(false)
        });
    }
    let shown = dialog.show(ui, |ui, _| {
        cx.rollback(mark);
        body(ui);
    });
    let output = shown.output;
    match (output.picked, output.closed) {
        (Some(index), _) => Answer::Picked(index),
        (None, None) => Answer::Open,
        // A dropdown open in the body (a rebase step's action) closes first, as it would on its
        // own if the shell had not taken the key.
        (None, Some(CloseReason::Escape)) if dropdown => {
            egui::Popup::close_all(ui.ctx());
            Answer::Open
        }
        (None, Some(CloseReason::Escape)) => {
            cx.send(Message::Key(egui::Key::Escape, cx.app.modifiers));
            Answer::Open
        }
        (None, Some(_)) => Answer::Closed,
    }
}
