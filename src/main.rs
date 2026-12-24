//! Persona Traffic Generator — main entry point.

// Release Windows builds use the GUI subsystem so double-clicking the .exe
// opens the app window without a console. Debug builds keep a console.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use persona_traffic_generator::{run_gui, ConfigManager};

fn main() {
    let mut config = ConfigManager::discover();
    config.load_all();
    if let Err(err) = run_gui(config) {
        eprintln!("GUI failed to start: {err}");
        std::process::exit(1);
    }
}
