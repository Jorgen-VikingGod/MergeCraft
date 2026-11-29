#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result {
    // Must stay first: git starts this executable as its editor during rebases.
    mergecraft_core::editor::run_if_requested();
    mergecraft_ui::run()
}
