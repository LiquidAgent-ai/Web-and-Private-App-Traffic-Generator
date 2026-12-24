//! Zscaler Lab — Persona Traffic Generator.
//!
//! Lab policy-validation traffic only: headed Chromium browsing, persona configs,
//! JSONL logs, and screenshots. No logins, no credential storage, no malware execution.

pub mod behavior;
pub mod browser;
pub mod classifier;
pub mod config;
pub mod executor;
pub mod gui;
pub mod helpers;
pub mod logging;
pub mod models;
pub mod session;
pub mod state;

pub use config::ConfigManager;
pub use gui::run_gui;
