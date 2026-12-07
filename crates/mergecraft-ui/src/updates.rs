//! New releases, through craft-update: Help › Check for updates…, the check when MergeCraft
//! starts (Settings › Appearance), and the prompt that offers a release it found.
//!
//! craft-update reads the newest release on GitHub, picks the file for this system by its name
//! (`mergecraft-<version>-<os>-<arch>.<ext>`, as the release workflow names them), checks it
//! against the SHA-256 GitHub publishes for it, and installs it the way this copy was installed:
//! the app from the disk image over this one on macOS, the AppImage in place of this one on Linux.
//! Where it can't (a package from apt, an installer that isn't code-signed), the prompt offers the
//! download page instead.
//!
//! The updater draws on a dialog host of its own, after MergeCraft's views. What it asks of the app
//! comes back as a [`Message`]: open a page, or close the window so that the update installs.

use craft_ui::dialog::{DialogHost, DialogId};
use craft_update::stack_dialogs::{CheckChoice, UpdateCheckDialog};
use craft_update::updater::{Action, Status, Updater};

use crate::app::Message;

/// The version running.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// MergeCraft, as craft-update knows it: its releases, the names of their files, and how the
/// prompt shows it.
pub static APP: craft_update::App = craft_update::App {
    icon_png: Some(include_bytes!("../assets/icon-128.png")),
    accent: Some([0x2e, 0x8f, 0xf0]),
    developer: "Jürgen Könnemann",
    // The macOS bundle id and the Linux desktop entry of the installers (`identifier` in the
    // packager's settings).
    bundle_id_override: Some("io.github.mergecraft.desktop"),
    ..craft_update::App::new(
        "mergecraft",
        "MergeCraft",
        "Git client",
        "Jorgen-VikingGod/MergeCraft",
    )
};

/// The updater's own messages in the interface language.
fn translate(text: &str, args: &[(&str, &str)]) -> String {
    crate::i18n::trf(text, args)
}

pub struct Updates {
    updater: Updater,
    dialogs: DialogHost,
    /// The open check dialog.
    result: Option<DialogId>,
    /// The check dialog is wanted: a check was asked for, or the last update has news.
    shown: bool,
    /// The last update's news opened the check dialog; it does so once.
    announced: bool,
    /// Whether the check at start may run. Copies started for tests, pictures, benchmarks or
    /// scripts don't ask GitHub unless asked to.
    automatic: bool,
}

impl Updates {
    pub fn new(automatic: bool) -> Self {
        Self {
            updater: Updater::new(&APP, VERSION).with_translator(translate),
            dialogs: DialogHost::new(),
            result: None,
            shown: false,
            announced: false,
            automatic,
        }
    }

    /// Help › Check for updates…: works with the check at start turned off too.
    pub fn check_now(&mut self) {
        self.updater.check_now();
        self.shown = true;
    }

    /// Whether one of the updater's dialogs is open.
    pub fn is_open(&self) -> bool {
        self.dialogs.shows_modal()
    }

    /// Once a frame, after MergeCraft's views. `check_at_start` is the setting; `can_start` is
    /// false while MergeCraft is in the middle of something an update must not cut short.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        check_at_start: bool,
        can_start: bool,
    ) -> Vec<Message> {
        let ctx = ui.ctx().clone();
        let mut messages = Vec::new();
        if self.automatic && check_at_start {
            self.updater.check_at_start();
        } else {
            self.updater.read_last_update();
        }
        if !self.announced
            && matches!(
                self.updater.status(),
                Status::Updated(_) | Status::InstallFailed(_)
            )
        {
            self.announced = true;
            self.shown = true;
        }
        self.updater.tick(&ctx);
        match self.updater.run(&mut self.dialogs, can_start) {
            Action::OpenUrl(url) => messages.push(Message::OpenLink(url)),
            // The usual close, which waits for the settings to be saved; the update's helper
            // starts as the window goes (`exit`).
            Action::Close => messages.push(Message::CloseRequested),
            _ => {}
        }
        if let Some(answer) = self.dialogs.take::<UpdateCheckDialog>() {
            self.result = None;
            match answer.ok() {
                Some(CheckChoice::CheckNow | CheckChoice::CheckAgain) => self.updater.check_now(),
                Some(CheckChoice::RestartToUpdate) => self.updater.restart_to_update(),
                _ => {
                    self.updater.dismiss_status();
                    self.shown = false;
                }
            }
        }
        // A release found shows in the updater's prompt rather than in the check dialog.
        let status = self.updater.status().clone();
        let wanted = self.shown && status != Status::Idle && !self.updater.prompt_open();
        if wanted {
            if let Ok(id) = self
                .dialogs
                .open_unless_open(UpdateCheckDialog::new(VERSION))
            {
                self.result = Some(id);
            }
            if let Some(dialog) = self
                .result
                .and_then(|id| self.dialogs.get_mut_by_id::<UpdateCheckDialog>(id))
            {
                dialog.set_app(&APP);
                dialog.set_status(status);
            }
        } else if let Some(id) = self.result.take() {
            self.dialogs.cancel_by_id(&ctx, id);
        }
        self.dialogs.run(ui);
        messages
    }

    /// Offers a made-up release `version`, as a check that found it would
    /// (`MERGECRAFT_SHOT_OPEN=update`).
    pub fn preview(&mut self, version: &str) {
        self.updater.offer(craft_update::Release {
            tag: format!("v{version}"),
            version: craft_update::parse_version(version),
            name: format!("MergeCraft {version}"),
            html_url: format!("{}/tag/v{version}", APP.releases_url()),
            ..Default::default()
        });
    }

    /// As the window closes: an update that is ready starts installing.
    pub fn exit(&mut self) {
        self.updater.start_pending_update();
    }
}

#[cfg(test)]
mod tests {
    use super::APP;
    use craft_update::{Arch, Asset, Os, Platform, Release, pick_asset};

    /// The names the release workflow gives the installers.
    fn release(version: &str) -> Release {
        let names = [
            format!("mergecraft-{version}-windows-x64.msi"),
            format!("mergecraft-{version}-macos-aarch64.dmg"),
            format!("mergecraft-{version}-macos-x86_64.dmg"),
            format!("mergecraft-{version}-linux-x86_64.deb"),
            format!("mergecraft-{version}-linux-x86_64.AppImage"),
        ];
        Release {
            tag: format!("v{version}"),
            version: craft_update::parse_version(version),
            assets: names
                .into_iter()
                .map(|name| Asset {
                    url: format!("https://example.invalid/{name}"),
                    name,
                    size: 1,
                    sha256: None,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn each_system_finds_its_installer_in_a_release() {
        let release = release("1.2.3");
        let stems: Vec<&str> = APP.stems().collect();
        let picked = |os, arch| {
            let platform = Platform { os, arch };
            pick_asset(&release, &stems, platform, platform.default_kinds())
                .map(|(asset, _)| asset.name.clone())
        };
        assert_eq!(
            picked(Os::Windows, Arch::X64).as_deref(),
            Some("mergecraft-1.2.3-windows-x64.msi")
        );
        assert_eq!(
            picked(Os::MacOs, Arch::Arm64).as_deref(),
            Some("mergecraft-1.2.3-macos-aarch64.dmg")
        );
        assert_eq!(
            picked(Os::MacOs, Arch::X64).as_deref(),
            Some("mergecraft-1.2.3-macos-x86_64.dmg")
        );
        assert_eq!(
            picked(Os::Linux, Arch::X64).as_deref(),
            Some("mergecraft-1.2.3-linux-x86_64.AppImage")
        );
    }

    #[test]
    fn the_running_version_is_a_release_version() {
        assert!(craft_update::parse_version(super::VERSION).is_some());
    }
}
