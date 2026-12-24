//! Utility helpers for time, randomness, files, and path discovery.

use chrono::Utc;
use rand::seq::IndexedRandom;
use rand::RngExt;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

pub fn utc_now_iso() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

pub fn utc_now_file_stamp() -> String {
    Utc::now().format("%Y%m%d_%H%M%S").to_string()
}

pub fn chance(probability: f64) -> bool {
    rand::random::<f64>() < probability
}

pub fn rand_range_u32(low: u32, high: u32) -> u32 {
    if low >= high {
        return low;
    }
    rand::random_range(low..=high)
}

pub fn rand_float_range(low: f64, high: f64) -> f64 {
    if (high - low).abs() < f64::EPSILON {
        return low;
    }
    if high < low {
        return rand::random_range(high..low);
    }
    rand::random_range(low..high)
}

pub fn choose<'a, T>(items: &'a [T]) -> Option<&'a T> {
    items.choose(&mut rand::rng())
}

pub fn weighted_index(weights: &[i32]) -> Option<usize> {
    if weights.is_empty() {
        return None;
    }
    let total: i64 = weights.iter().map(|w| i64::from((*w).max(0))).sum();
    if total <= 0 {
        return Some(rand::random_range(0..weights.len()));
    }
    let mut pick = rand::rng().random_range(0..total);
    for (idx, weight) in weights.iter().enumerate() {
        pick -= i64::from((*weight).max(0));
        if pick < 0 {
            return Some(idx);
        }
    }
    Some(weights.len() - 1)
}

pub fn dwell_bounds(values: &[f64], default: (f64, f64)) -> (f64, f64) {
    if values.len() >= 2 {
        (values[0], values[1])
    } else {
        default
    }
}

pub fn ensure_dir(path: impl AsRef<Path>) -> std::io::Result<PathBuf> {
    let p = path.as_ref().to_path_buf();
    fs::create_dir_all(&p)?;
    Ok(p)
}

pub fn load_json(path: impl AsRef<Path>) -> anyhow::Result<Value> {
    let text = fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save_json(path: impl AsRef<Path>, data: &impl Serialize) -> anyhow::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let text = serde_json::to_string_pretty(data)?;
    fs::write(path, text)?;
    Ok(())
}

pub fn append_jsonl(path: impl AsRef<Path>, record: &impl Serialize) -> anyhow::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let mut writer = BufWriter::new(&mut file);
    serde_json::to_writer(&mut writer, record)?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(())
}

pub fn is_valid_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

pub fn is_valid_fqdn(fqdn: &str) -> bool {
    if fqdn.is_empty() || fqdn.contains(' ') {
        return false;
    }
    let parts: Vec<&str> = fqdn.split('.').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty())
}

/// Locate the project root that contains `config/`.
pub fn discover_root() -> PathBuf {
    if let Ok(cwd) = std::env::current_dir() {
        if cwd.join("config").is_dir() {
            return cwd;
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut dir = exe.parent().map(Path::to_path_buf);
        while let Some(current) = dir {
            if current.join("config").is_dir() {
                return current;
            }
            dir = current.parent().map(Path::to_path_buf);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn hostname_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.to_string()))
}

pub fn open_folder(path: &Path) {
    let path_str = path.to_string_lossy().to_string();
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer").arg(&path_str).spawn();
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(&path_str).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(&path_str).spawn();
    }
}
