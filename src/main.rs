//! Persona Traffic Generator — main entry point.

use persona_traffic_generator::{run_gui, ConfigManager};

fn main() {
    let mut config = ConfigManager::discover();
    config.load_all();
    if let Err(err) = run_gui(config) {
        eprintln!("GUI failed to start: {err}");
        std::process::exit(1);
    }
}
