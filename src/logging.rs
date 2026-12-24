//! Logging: event JSONL, summary, errors, screenshots.

use crate::helpers::{append_jsonl, ensure_dir, utc_now_file_stamp, utc_now_iso};
use crate::models::{ActionResult, RuntimeStatus};
use serde_json::json;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

pub struct EventLogger {
    event_path: PathBuf,
    error_path: PathBuf,
}

impl EventLogger {
    pub fn new(log_dir: impl AsRef<Path>) -> Self {
        let log_dir = ensure_dir(log_dir).unwrap_or_else(|_| PathBuf::from("logs"));
        let stamp = utc_now_file_stamp();
        Self {
            event_path: log_dir.join(format!("events_{stamp}.jsonl")),
            error_path: log_dir.join("errors.log"),
        }
    }

    pub fn log_event(&self, persona: &str, result: &ActionResult) {
        let plan = result.action_plan.as_ref();
        let record = json!({
            "timestamp": utc_now_iso(),
            "persona": persona,
            "behavior_type": plan.map(|p| p.behavior_type.as_str()).unwrap_or(""),
            "category": plan.map(|p| p.category.as_str()).unwrap_or(""),
            "action": plan.map(|p| p.action_label.as_str()).unwrap_or(""),
            "url": result.final_url,
            "result": result.result_type.as_str(),
            "page_title": result.page_title,
            "latency_ms": result.latency_ms,
            "click_depth": result.click_depth,
            "screenshot_path": result.screenshot_path,
            "notes": result.notes,
        });
        let _ = append_jsonl(&self.event_path, &record);
    }

    pub fn log_error(&self, msg: &str, exc: Option<&str>) {
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.error_path)
        {
            let _ = writeln!(file, "[{}] {}", utc_now_iso(), msg);
            if let Some(exc) = exc {
                let _ = writeln!(file, "{exc}");
            }
        }
    }
}

pub struct SummaryLogger {
    summary_path: PathBuf,
}

impl SummaryLogger {
    pub fn new(log_dir: impl AsRef<Path>) -> Self {
        let log_dir = ensure_dir(log_dir).unwrap_or_else(|_| PathBuf::from("logs"));
        let stamp = utc_now_file_stamp();
        Self {
            summary_path: log_dir.join(format!("summary_{stamp}.json")),
        }
    }

    pub fn write_summary(&self, status: &RuntimeStatus, domains: &std::collections::HashSet<String>) {
        let mut data = serde_json::to_value(status).unwrap_or_else(|_| json!({}));
        if let Some(obj) = data.as_object_mut() {
            obj.insert("unique_domains".into(), json!(domains.len()));
            obj.insert("timestamp".into(), json!(utc_now_iso()));
        }
        if let Ok(text) = serde_json::to_string_pretty(&data) {
            let _ = std::fs::write(&self.summary_path, text);
        }
    }
}

pub struct ScreenshotManager {
    screenshot_dir: PathBuf,
}

impl ScreenshotManager {
    pub fn new(screenshot_dir: impl AsRef<Path>) -> Self {
        let screenshot_dir =
            ensure_dir(screenshot_dir).unwrap_or_else(|_| PathBuf::from("screenshots"));
        Self { screenshot_dir }
    }

    pub fn capture_path(&self, label: &str) -> String {
        let stamp = utc_now_file_stamp();
        let truncated: String = label.chars().take(40).collect();
        let safe: String = truncated
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.screenshot_dir
            .join(format!("{stamp}_{safe}.png"))
            .to_string_lossy()
            .to_string()
    }
}
