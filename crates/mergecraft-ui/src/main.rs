#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    // Must stay first: git starts this executable as its editor during rebases.
    mergecraft_core::editor::run_if_requested();
    // Then: on Windows an update's helper starts this executable to finish installing it.
    if mergecraft_ui::finish_update() {
        return Ok(());
    }
    mergecraft_ui::run()
}
