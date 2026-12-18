//! The window: runs the app's tasks, turns egui's input into messages and draws each frame.
//!
//! This is the only place that knows both egui and the async runtime. Everything else
//! either draws (`views`) or decides (`app`).

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use egui::{Event, ViewportCommand};
use futures::StreamExt;
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use crate::app::{App, Effect, Message, Pick, WindowAction};
use crate::appearance::Desktop;
use crate::task::Task;
use crate::{instance, views, window};

/// The window, once there is one, for work started before it to wake it.
type Wake = Arc<OnceLock<egui::Context>>;

/// What starts before the window: the async runtime, and the app with its first tasks, so the
/// repositories are read while the window and its graphics are being made.
pub struct Early {
    runtime: Runtime,
    inbox: Receiver<Message>,
    outbox: Sender<Message>,
    app: App,
    wake: Wake,
}

impl Early {
    pub fn start(repo: Option<String>) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(4)
            .enable_all()
            .build()
            .expect("the async runtime starts");
        // Loading the syntaxes takes a moment: done now, not when the first diff wants colours.
        runtime.spawn_blocking(crate::highlight::warm_up);
        let (outbox, inbox) = channel();
        // Whether the desktop is dark isn't known yet: the window says before its first frame.
        let (app, task) = App::boot(repo, false);
        let wake = Wake::default();
        spawn_task(&runtime, &outbox, &wake, task);
        Self {
            runtime,
            inbox,
            outbox,
            app,
            wake,
        }
    }
}

/// Runs a task; its messages go to the inbox, and wake the window once there is one.
fn spawn_task(runtime: &Runtime, outbox: &Sender<Message>, wake: &Wake, task: Task<Message>) {
    let Some(mut stream) = task.into_stream() else {
        return;
    };
    let (outbox, wake) = (outbox.clone(), Arc::clone(wake));
    runtime.spawn(async move {
        while let Some(message) = stream.next().await {
            // git prints progress many times a second; a line shown 30 times a second is enough.
            let progress = matches!(message, Message::Progress(..));
            if outbox.send(message).is_err() {
                break;
            }
            // Before the window, the messages wait for its first frame.
            let Some(ctx) = wake.get() else { continue };
            if progress {
                ctx.request_repaint_after(Duration::from_millis(33));
            } else {
                ctx.request_repaint();
            }
        }
    });
}

pub struct Shell {
    app: App,
    runtime: Runtime,
    inbox: Receiver<Message>,
    outbox: Sender<Message>,
    wake: Wake,
    ctx: egui::Context,
    watchers: HashMap<String, JoinHandle<()>>,
    /// File dialogs that never block the window (craft-dialogs).
    dialogs: craft_dialogs::Dialogs<Pick>,
    desktop: Desktop,
    /// What the window currently shows, to send changes only.
    shown: Shown,
    /// `MERGECRAFT_SHOT=file.png` saves a picture of the window and quits, for documentation.
    shot: Option<Shot>,
    /// When to see next whether a repository is due for its background fetch.
    next_fetch_check: std::time::Instant,
    /// Whether the window had the focus last frame: getting it back reads the repository again.
    focused: bool,
    /// What the craft-ui runtime is told before each frame (`craft.rs`).
    runtime_input: crate::craft::Runtime,
    /// The control server, when `MERGECRAFT_CONTROL_PORT` asks for one (craft-automation).
    control: Option<crate::control::Control>,
    /// The benchmark probe, when `MERGECRAFT_BENCH` asks for it.
    bench: Option<crate::bench::Bench>,
    /// Frames drawn so far.
    frames: u64,
    /// Messages handled so far that may change the menus (`Message::may_change_menus`): the
    /// app's state changes only with a message.
    handled: u64,
    /// New releases: the check, its dialogs and the update (`updates.rs`).
    updates: crate::updates::Updates,
}

struct Shot {
    file: std::path::PathBuf,
    frames: u32,
    asked: bool,
    /// `MERGECRAFT_SHOT_REBASE_ACTIONS`: the action of each step, set once the rebase editor has
    /// loaded its commits.
    rebase_plan: Option<Vec<&'static str>>,
}

/// `MERGECRAFT_SHOT_REBASE_ACTIONS=pick,reword,squash,…`: unknown names are left as pick.
/// Escape closes an open egui dropdown (a rebase step's action, say) and nothing else, as the
/// menus do: the editor behind it stays open. `open` is whether one was open as the frame began,
/// since it may have closed itself on the key already.
fn escape_closes_dropdown(ctx: &egui::Context, open: bool) -> bool {
    if open {
        egui::Popup::close_all(ctx);
    }
    open
}

fn shot_rebase_plan() -> Option<Vec<&'static str>> {
    let list = std::env::var("MERGECRAFT_SHOT_REBASE_ACTIONS").ok()?;
    Some(list.split(',').map(rebase_action).collect())
}

/// A rebase step's action by name; an unknown name is pick.
fn rebase_action(name: &str) -> &'static str {
    let name = name.trim();
    ["pick", "reword", "edit", "squash", "fixup", "drop"]
        .into_iter()
        .find(|each| *each == name)
        .unwrap_or("pick")
}

#[derive(Default, PartialEq)]
struct Shown {
    title: String,
    dark: Option<bool>,
    system_dark: Option<bool>,
    measured: bool,
}

impl Shell {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        early: Early,
        frame: craft_window::policy::Frame,
        desktop: Desktop,
    ) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        // The app owns zoom (Ctrl +, Ctrl -), through its settings; the craft-ui runtime applies
        // it as the interface scale.
        let Early {
            runtime,
            inbox,
            outbox,
            mut app,
            wake,
        } = early;
        let _ = wake.set(cc.egui_ctx.clone());
        crate::bench::mark("shell");
        desktop.settle();
        crate::bench::mark("desktop");
        let system_dark = desktop.dark(&cc.egui_ctx);
        app.frame = frame;
        let ctx = cc.egui_ctx.clone();
        let dialogs = craft_dialogs::Dialogs::new(craft_dialogs::Wake::new(move || {
            ctx.request_repaint();
        }));
        let control = crate::control::Control::start(&cc.egui_ctx);
        let bench = crate::bench::Bench::from_env();
        let shot = std::env::var_os("MERGECRAFT_SHOT").map(|file| Shot {
            file: file.into(),
            frames: 0,
            asked: false,
            rebase_plan: shot_rebase_plan(),
        });
        // A build from source, a picture, a benchmark or a scripted run never asks GitHub by
        // itself; Help › Check for updates… still does.
        let automatic =
            !cfg!(debug_assertions) && control.is_none() && bench.is_none() && shot.is_none();
        if shot.is_some() {
            app.hidden_path = std::env::var("MERGECRAFT_SHOT_HIDE")
                .ok()
                .filter(|hidden| !hidden.is_empty());
        }
        let mut shell = Self {
            app,
            runtime,
            inbox,
            outbox,
            wake,
            ctx: cc.egui_ctx.clone(),
            watchers: HashMap::new(),
            dialogs,
            desktop,
            shown: Shown {
                system_dark: Some(system_dark),
                ..Shown::default()
            },
            next_fetch_check: std::time::Instant::now(),
            focused: true,
            runtime_input: crate::craft::Runtime::default(),
            control,
            bench,
            frames: 0,
            handled: 0,
            shot,
            updates: crate::updates::Updates::new(automatic),
        };
        if system_dark != shell.app.system_dark {
            shell.handle(Message::SystemTheme(system_dark));
        }
        shell.listen_for_launches();
        shell
    }

    /// Later launches hand their repository over to this window.
    fn listen_for_launches(&self) {
        let (outbox, ctx) = (self.outbox.clone(), self.ctx.clone());
        self.runtime.spawn(instance::listen(move |path| {
            let sent = outbox.send(Message::Instance(path)).is_ok();
            ctx.request_repaint();
            sent
        }));
    }

    /// Starts a task; its messages arrive in the inbox, and wake the window up.
    fn dispatch(&self, task: Task<Message>) {
        spawn_task(&self.runtime, &self.outbox, &self.wake, task);
    }

    fn handle(&mut self, message: Message) {
        if matches!(message, Message::Instance(_)) {
            self.ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if message.may_change_menus() {
            self.handled += 1;
        }
        let task = self.app.update(message);
        for effect in std::mem::take(&mut self.app.effects) {
            match effect {
                Effect::Copy(text) => self.ctx.copy_text(text),
                Effect::Quit => self.ctx.send_viewport_cmd(ViewportCommand::Close),
                Effect::Ask(pick) => self.dialogs.ask(pick.dialog(), pick),
                Effect::CheckForUpdates => self.updates.check_now(),
                Effect::Window(action) => {
                    let (maximized, fullscreen) = (self.app.maximized, self.app.fullscreen);
                    self.ctx.send_viewport_cmd(match action {
                        WindowAction::Minimize => ViewportCommand::Minimized(true),
                        WindowAction::ToggleMaximize => ViewportCommand::Maximized(!maximized),
                        WindowAction::ToggleFullscreen => ViewportCommand::Fullscreen(!fullscreen),
                        WindowAction::Drag => ViewportCommand::StartDrag,
                        WindowAction::Resize(edge) => ViewportCommand::BeginResize(edge),
                    });
                }
            }
        }
        self.dispatch(task);
    }

    /// Keeps one watcher per open repository.
    fn sync_watchers(&mut self) {
        self.watchers.retain(|path, handle| {
            let open = self.app.tabs.iter().any(|tab| tab.path == *path);
            if !open {
                handle.abort();
            }
            open
        });
        for tab in &self.app.tabs {
            if self.watchers.contains_key(&tab.path) {
                continue;
            }
            let (outbox, ctx) = (self.outbox.clone(), self.ctx.clone());
            let handle = self
                .runtime
                .spawn(crate::app::watch(tab.path.clone(), move |message| {
                    let sent = outbox.send(message).is_ok();
                    ctx.request_repaint();
                    sent
                }));
            self.watchers.insert(tab.path.clone(), handle);
        }
    }

    /// Reads what the window reports and tells the app about changes.
    /// `dropdown`: an egui dropdown was open as the frame began (see [`escape_closes_dropdown`]).
    fn read_input(&mut self, ctx: &egui::Context, dropdown: bool) {
        let size = ctx.content_rect().size();
        let (events, modifiers, pointer) = ctx.input(|input| {
            (
                input.events.clone(),
                input.modifiers,
                input.pointer.latest_pos(),
            )
        });
        let system_dark = self.desktop.dark(ctx);
        self.app.modifiers = modifiers;
        (self.app.maximized, self.app.fullscreen) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.maximized.unwrap_or(false),
                viewport.fullscreen.unwrap_or(false),
            )
        });
        if let Some(position) = pointer {
            self.app.cursor = position;
        }
        if size != self.app.window {
            self.handle(Message::WindowResized(size));
        }
        if Some(system_dark) != self.shown.system_dark {
            self.shown.system_dark = Some(system_dark);
            self.handle(Message::SystemTheme(system_dark));
        }
        // Answers of file dialogs closed since the last frame.
        for (pick, answer) in self.dialogs.take_answers() {
            match answer {
                craft_dialogs::Answer::Paths(mut paths) if !paths.is_empty() => {
                    self.handle(Message::Picked(pick, paths.swap_remove(0)));
                }
                craft_dialogs::Answer::Unavailable(why) => {
                    self.handle(Message::DialogFailed(why));
                }
                _ => {}
            }
        }
        // Typing goes to the field that has the keyboard. Shortcuts with Ctrl/⌘, Escape
        // and F5 and F11 still work from fields.
        let typing = ctx.egui_wants_keyboard_input();
        for event in events {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            // Ctrl+A in a field selects its text rather than the files, and Ctrl+Z / Ctrl+Y
            // undo typing there rather than the last git operation.
            let field_key = matches!(key, egui::Key::A | egui::Key::Z | egui::Key::Y);
            let global = (modifiers.command && !(typing && field_key))
                || matches!(key, egui::Key::Escape | egui::Key::F5 | egui::Key::F11);
            if key == egui::Key::Escape && escape_closes_dropdown(ctx, dropdown) {
                continue;
            }
            if global || !typing {
                self.handle(Message::Key(key, modifiers));
            }
        }
    }

    /// Asks for the picture once the first repository has had time to load.
    fn take_shot(&mut self, ctx: &egui::Context) {
        let Some(shot) = &mut self.shot else { return };
        shot.frames += 1;
        // MERGECRAFT_SHOT_OPEN=menu|pull|changes|split|settings|rebase|delete|checkout|discards|clone|lfs|about|branch-menu|discard-hunk|conflict:<path>|settings:<page> also opens that, to see how it looks.
        // A list (`changes,discard-hunk`) opens one after the other, 20 frames apart.
        let steps: Vec<String> = std::env::var("MERGECRAFT_SHOT_OPEN")
            .map(|what| what.split(',').map(str::to_owned).collect())
            .unwrap_or_default();
        if shot.frames % 20 == 0
            && let Some(what) = steps.get((shot.frames / 20).wrapping_sub(1) as usize)
        {
            if let Some(message) = self.open_message(what) {
                self.handle(message);
            }
            return;
        }
        // Once the rebase editor has its commits, give them the planned actions and highlight
        // the first one again.
        if shot.rebase_plan.is_some()
            && let Some(crate::app::Overlay::Rebase(state)) = &self.app.overlay
            && !state.loading
            && !state.steps.is_empty()
        {
            let plan = shot.rebase_plan.take().unwrap_or_default();
            for (index, action) in plan.into_iter().enumerate() {
                self.handle(Message::RebaseSetAction(index, action));
            }
            self.handle(Message::RebaseFocus(0));
            ctx.request_repaint();
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(100));
        let planned = shot.rebase_plan.is_none()
            || std::env::var("MERGECRAFT_SHOT_OPEN").as_deref() != Ok("rebase");
        if shot.frames > 40 + 20 * steps.len().max(1) as u32
            && planned
            && !shot.asked
            && self.app.current().is_some_and(|tab| !tab.loading)
        {
            shot.asked = true;
            let (file, close) = (shot.file.clone(), ctx.clone());
            ctx.request_screenshot(move |image| {
                let bytes: Vec<u8> = image
                    .pixels
                    .iter()
                    .flat_map(|pixel| pixel.to_array())
                    .collect();
                if let Some(picture) =
                    image::RgbaImage::from_raw(image.width() as u32, image.height() as u32, bytes)
                {
                    let _ = picture.save(&file);
                }
                close.send_viewport_cmd(ViewportCommand::Close);
            });
        }
    }

    /// Runs what scripts asked for through the control server.
    fn run_control(&mut self, ctx: &egui::Context) {
        let Some(control) = &mut self.control else {
            return;
        };
        for wish in control.run(ctx, &self.app) {
            match wish {
                crate::control::Wish::Send(messages) => {
                    for message in messages {
                        self.handle(message);
                    }
                }
                crate::control::Wish::Open(what) => {
                    if let Some(message) = self.open_message(&what) {
                        self.handle(message);
                    }
                }
                crate::control::Wish::RebaseActions(actions) => {
                    for (index, action) in actions.iter().enumerate() {
                        self.handle(Message::RebaseSetAction(index, rebase_action(action)));
                    }
                    self.handle(Message::RebaseFocus(0));
                }
            }
        }
    }

    /// What `MERGECRAFT_SHOT_OPEN` (and the control server's `ui.open`) opens:
    /// menu|pull|changes|split|settings|rebase|delete|checkout|discards|clone|lfs|about|branch-menu|discard-hunk|conflict:<path>|settings:<page>.
    fn open_message(&mut self, what: &str) -> Option<Message> {
        Some(match what {
            "menu" => {
                self.app.cursor = egui::Pos2::new(420.0, 110.0);
                Message::OpenMenu(crate::actions::MenuRequest::Repository)
            }
            // The menu of the current branch on its commit, as from a right-click on its label.
            "branch-menu" => {
                let tab = self.app.current()?;
                let (sha, branch) = (tab.refs.head.clone()?, tab.current_branch()?);
                let focus = Some(crate::actions::RefTarget::Local(branch.to_owned()));
                self.app.cursor = egui::Pos2::new(420.0, 110.0);
                Message::OpenMenu(crate::actions::MenuRequest::Commit { sha, focus })
            }
            "pull" => Message::Action(crate::actions::Action::Pull),
            "changes" => Message::SetView(crate::app::View::Changes),
            "split" => Message::SetSplit(true),
            "settings" => Message::OpenSettings,
            // settings:git and so on open that page.
            page if page.starts_with("settings:") => {
                let wanted = &page["settings:".len()..];
                if let Some(found) = crate::app::SettingsPage::ALL
                    .into_iter()
                    .find(|each| format!("{each:?}").eq_ignore_ascii_case(wanted))
                {
                    self.handle(Message::SettingsPage(found));
                }
                Message::OpenSettings
            }
            "discards" => Message::OpenDiscards,
            "lfs" => Message::OpenLfsLocks,
            "about" => Message::OpenAbout,
            // The prompt for a made-up newer release.
            "update" => {
                self.updates.preview("99.0.0");
                Message::Tick
            }
            "palette" => Message::Palette(true),
            "clone" => Message::Action(crate::actions::Action::Clone),
            // MERGECRAFT_SHOT_REBASE_BASE=<sha> rebases onto that commit instead of the root.
            "rebase" => Message::OpenRebase(
                std::env::var("MERGECRAFT_SHOT_REBASE_BASE")
                    .ok()
                    .filter(|sha| !sha.is_empty()),
            ),
            // rebase:<sha> rebases onto that commit.
            plan if plan.starts_with("rebase:") => {
                Message::OpenRebase(Some(plan["rebase:".len()..].to_owned()))
            }
            // The right-click menu of the first changed line in local changes.
            "diff-menu" => {
                let pane = &self.app.current()?.changes_pane;
                let line = pane
                    .diff
                    .as_ref()?
                    .hunks
                    .first()?
                    .lines
                    .iter()
                    .position(|line| matches!(line.t, '+' | '-'))?;
                self.app.cursor = egui::Pos2::new(700.0, 260.0);
                Message::OpenMenu(crate::actions::MenuRequest::Diff {
                    key: crate::app::PaneKey::Changes,
                    hunk: 0,
                    line: Some(line),
                    mode: Some("stage"),
                    lines: true,
                })
            }
            // The first hunk of the file shown in local changes, asked to be discarded.
            "discard-hunk" => Message::HunkAction(0, "discard"),
            // conflict:<path> opens the resolver on that conflicted file.
            file if file.starts_with("conflict:") => {
                Message::OpenConflict(file["conflict:".len()..].to_owned())
            }
            "delete" => Message::Action(crate::actions::Action::DeleteBranch(
                "rust-migration".to_owned(),
            )),
            // With uncommitted changes, this asks what to do with them first.
            "checkout" => Message::Run(crate::command::Command::Checkout {
                reference: "main".to_owned(),
                kind: "local",
            }),
            _ => return None,
        })
    }

    /// Applies what changed in the app's look, title and zoom to the window.
    fn sync_window(&mut self, ctx: &egui::Context) {
        if !self.shown.measured {
            self.app.look.measure(ctx);
            self.shown.measured = true;
            self.shown.dark = None;
        }
        if self.shown.dark != Some(self.app.look.dark) {
            self.app.look.apply(ctx);
            self.shown.dark = Some(self.app.look.dark);
        }
        let title = self.app.title();
        if title != self.shown.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.shown.title = title;
        }
    }
}

impl eframe::App for Shell {
    /// Runs before `ui`, also while the window is minimized: a close goes through the platform's
    /// own quit where it has one (craft-quit).
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Here rather than in `ui`, which a minimized window may not run: the settings are
        // saved before the window goes.
        // The runtime's close path (craft-ui): the settings are saved first, then the platform's
        // own quit takes the window where it has one (craft-quit).
        self.run_control(ctx);
        craft_ui::shell::embed::logic(ctx, || {
            self.handle(Message::CloseRequested);
            craft_ui::shell::embed::CloseDecision::Close
        });
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        window::save();
        self.updates.exit();
    }

    /// While taking a picture (`MERGECRAFT_SHOT`), the mouse is left out: wherever it happens to
    /// rest, it would otherwise light up a row or open a submenu in the picture.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // What the runtime gathered last frame (the menu entries chosen), and what it needs for
        // this one.
        let mut chosen = Vec::new();
        craft_ui::shell::embed::before_input(ctx, |output| {
            chosen = crate::craft::Runtime::fired(&self.app, &output);
            self.runtime_input.frame_input(&mut self.app, self.handled)
        });
        for message in chosen {
            self.handle(message);
        }
        if let Some(bench) = &mut self.bench {
            bench.input(ctx, raw_input);
        }
        if self.shot.is_some() {
            raw_input.events.retain(|event| {
                !matches!(
                    event,
                    egui::Event::PointerMoved(_)
                        | egui::Event::PointerButton { .. }
                        | egui::Event::MouseWheel { .. }
                )
            });
            raw_input.events.push(egui::Event::PointerGone);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let built = std::time::Instant::now();
        if self.frames == 0 {
            crate::bench::mark("first-frame");
        }
        self.frames += 1;
        craft_ui::shell::embed::before_ui(ui.ctx(), frame);
        let ctx = ui.ctx().clone();
        while let Ok(message) = self.inbox.try_recv() {
            self.handle(message);
        }
        let dropdown = egui::Popup::is_any_open(&ctx);
        self.read_input(&ctx, dropdown);
        self.sync_window(&ctx);
        self.sync_watchers();
        self.take_shot(&ctx);
        window::track(&ctx);

        let messages = views::root(ui, &self.app);
        let busy = !messages.is_empty();
        for message in messages {
            self.handle(message);
        }
        if !self.app.toasts.is_empty() {
            self.handle(Message::Tick);
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        let focused = ctx.input(|input| input.focused);
        if focused && !self.focused {
            self.handle(Message::WindowFocused);
        }
        self.focused = focused;
        // Background fetches: the app decides which repositories are due; this only wakes it.
        if self.app.settings.history.auto_fetch_minutes > 0 {
            let now = std::time::Instant::now();
            if now >= self.next_fetch_check {
                self.handle(Message::AutoFetchTick);
                self.next_fetch_check = now + Duration::from_secs(30);
            }
            ctx.request_repaint_after(self.next_fetch_check.saturating_duration_since(now));
        }
        // An Escape that no field or menu took reaches the window as a cancel (craft-ui).
        let modifiers = self.app.modifiers;
        let mut cancelled = false;
        craft_ui::runtime::keys::with_window_intents(&ctx, false, |intents| {
            cancelled = intents.take(craft_ui::runtime::keys::Intent::Cancel);
            cancelled
        });
        // The update's dialogs take their own Escape.
        if cancelled && !escape_closes_dropdown(&ctx, dropdown) && !self.updates.is_open() {
            self.handle(Message::Key(egui::Key::Escape, modifiers));
        }
        if busy {
            ctx.request_repaint();
        }
        // The update's dialogs, over the window. An update waits while git is at work.
        let can_start = self.app.busy.is_none();
        let check_at_start = self.app.settings.general.check_for_updates;
        for message in self.updates.show(ui, check_at_start, can_start) {
            self.handle(message);
        }
        if let Some(control) = &mut self.control {
            control.after_ui(&ctx);
        }
        if let Some(bench) = &mut self.bench {
            let history = self.app.current().is_some_and(|tab| {
                tab.view == crate::app::View::History && !tab.commits.is_empty()
            });
            bench.frame(&ctx, history, built, frame.info().cpu_usage);
        }
        // Last, so a dialog asked for anywhere this frame shows now, over this window.
        self.dialogs.show_pending(Some(&*frame));
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if window::rounded_for(&self.app.frame) {
            // The window is transparent outside its rounded corners.
            return [0.0; 4];
        }
        self.app.look.c.bg.to_normalized_gamma_f32()
    }
}
