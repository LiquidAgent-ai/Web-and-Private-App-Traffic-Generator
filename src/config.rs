//! Loads and manages all local configuration files.

use crate::helpers::{discover_root, ensure_dir, load_json, save_json};
use crate::models::{MalwareTest, Persona, PrivateApp, SafePrompt, SITE_CATEGORIES};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSettings {
    #[serde(default = "default_page_timeout")]
    pub page_timeout_ms: u64,
    #[serde(default = "default_nav_retry")]
    pub navigation_retry_count: u64,
    #[serde(default = "default_relaunch")]
    pub browser_relaunch_retry_count: u64,
    #[serde(default = "default_max_actions")]
    pub max_actions_before_browser_restart: u64,
    #[serde(default = "default_gui_refresh")]
    pub gui_refresh_interval_ms: u64,
    #[serde(default = "default_status_interval")]
    pub status_update_interval_seconds: u64,
    #[serde(default = "default_run_mode")]
    pub default_run_mode: String,
    #[serde(default = "default_intensity")]
    pub default_behavior_intensity: String,
}

fn default_page_timeout() -> u64 {
    30000
}
fn default_nav_retry() -> u64 {
    1
}
fn default_relaunch() -> u64 {
    3
}
fn default_max_actions() -> u64 {
    100
}
fn default_gui_refresh() -> u64 {
    1000
}
fn default_status_interval() -> u64 {
    5
}
fn default_run_mode() -> String {
    "mixed_realistic".into()
}
fn default_intensity() -> String {
    "medium".into()
}

impl Default for GlobalSettings {
    fn default() -> Self {
        Self {
            page_timeout_ms: 30000,
            navigation_retry_count: 1,
            browser_relaunch_retry_count: 3,
            max_actions_before_browser_restart: 100,
            gui_refresh_interval_ms: 1000,
            status_update_interval_seconds: 5,
            default_run_mode: "mixed_realistic".into(),
            default_behavior_intensity: "medium".into(),
        }
    }
}

pub struct ConfigManager {
    pub root: PathBuf,
    pub config_dir: PathBuf,
    pub personas_dir: PathBuf,
    pub global_settings: GlobalSettings,
    pub personas: BTreeMap<String, Persona>,
    pub private_apps: Vec<PrivateApp>,
    pub safe_prompts: Vec<SafePrompt>,
    pub malware_tests: Vec<MalwareTest>,
}

impl ConfigManager {
    pub fn discover() -> Self {
        Self::new(discover_root())
    }

    pub fn new(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let config_dir = root.join("config");
        let personas_dir = config_dir.join("personas");
        Self {
            root,
            config_dir,
            personas_dir,
            global_settings: GlobalSettings::default(),
            personas: BTreeMap::new(),
            private_apps: Vec::new(),
            safe_prompts: Vec::new(),
            malware_tests: Vec::new(),
        }
    }

    pub fn load_all(&mut self) {
        let _ = ensure_dir(&self.config_dir);
        let _ = ensure_dir(&self.personas_dir);
        let _ = ensure_dir(self.root.join("logs"));
        let _ = ensure_dir(self.root.join("screenshots"));
        self.load_global();
        self.load_personas();
        self.load_private_apps();
        self.load_safe_prompts();
        self.load_malware_tests();
    }

    fn load_global(&mut self) {
        let path = self.config_dir.join("global_settings.json");
        if path.exists() {
            match load_json(&path).and_then(|v| Ok(serde_json::from_value::<GlobalSettings>(v)?)) {
                Ok(settings) => self.global_settings = settings,
                Err(exc) => {
                    eprintln!("[ConfigManager] Failed to load global_settings.json: {exc}");
                    self.global_settings = GlobalSettings::default();
                }
            }
        } else {
            self.global_settings = GlobalSettings::default();
            let _ = save_json(&path, &self.global_settings);
        }
    }

    pub fn page_timeout_ms(&self) -> u64 {
        self.global_settings.page_timeout_ms
    }

    pub fn max_actions_before_browser_restart(&self) -> u64 {
        self.global_settings.max_actions_before_browser_restart
    }

    pub fn browser_relaunch_retry_count(&self) -> u64 {
        self.global_settings.browser_relaunch_retry_count
    }

    fn load_personas(&mut self) {
        self.personas.clear();
        let mut paths: Vec<PathBuf> = match fs::read_dir(&self.personas_dir) {
            Ok(entries) => entries
                .filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("json"))
                .collect(),
            Err(_) => Vec::new(),
        };
        paths.sort();
        for path in paths {
            match load_json(&path).and_then(|v| Ok(serde_json::from_value::<Persona>(v)?)) {
                Ok(persona) => {
                    self.personas.insert(persona.name.clone(), persona);
                }
                Err(exc) => {
                    eprintln!(
                        "[ConfigManager] Failed to load persona {}: {exc}",
                        path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
                    );
                }
            }
        }
    }

    pub fn persona_names(&self) -> Vec<String> {
        self.personas.keys().cloned().collect()
    }

    pub fn get_persona(&self, name: &str) -> Option<&Persona> {
        self.personas.get(name)
    }

    pub fn save_persona(&mut self, persona: Persona) -> anyhow::Result<()> {
        let path = self.personas_dir.join(format!("{}.json", persona.name));
        save_json(path, &persona.to_saved_json())?;
        self.personas.insert(persona.name.clone(), persona);
        Ok(())
    }

    pub fn load_private_apps(&mut self) {
        let path = self.config_dir.join("private_apps.json");
        if path.exists() {
            match load_json(&path) {
                Ok(Value::Array(items)) => {
                    self.private_apps = items
                        .into_iter()
                        .filter_map(|item| serde_json::from_value::<PrivateApp>(item).ok())
                        .collect();
                }
                Ok(_) => self.private_apps.clear(),
                Err(exc) => {
                    eprintln!("[ConfigManager] Failed to load private_apps.json: {exc}");
                    self.private_apps.clear();
                }
            }
        } else {
            self.private_apps.clear();
            let _ = save_json(&path, &self.private_apps);
        }
    }

    pub fn save_private_apps(&self) -> anyhow::Result<()> {
        save_json(self.config_dir.join("private_apps.json"), &self.private_apps)
    }

    fn load_safe_prompts(&mut self) {
        let path = self.config_dir.join("safe_prompts.json");
        if path.exists() {
            match load_json(&path).and_then(|v| Ok(serde_json::from_value::<Vec<SafePrompt>>(v)?)) {
                Ok(prompts) => self.safe_prompts = prompts,
                Err(exc) => {
                    eprintln!("[ConfigManager] Failed to load safe_prompts.json: {exc}");
                    self.safe_prompts.clear();
                }
            }
        } else {
            self.safe_prompts.clear();
            let _ = save_json(&path, &self.safe_prompts);
        }
    }

    fn load_malware_tests(&mut self) {
        let path = self.config_dir.join("malware_tests.json");
        if path.exists() {
            match load_json(&path).and_then(|v| Ok(serde_json::from_value::<Vec<MalwareTest>>(v)?)) {
                Ok(tests) => self.malware_tests = tests,
                Err(exc) => {
                    eprintln!("[ConfigManager] Failed to load malware_tests.json: {exc}");
                    self.malware_tests.clear();
                }
            }
        } else {
            self.malware_tests.clear();
            let _ = save_json(&path, &self.malware_tests);
        }
    }

    pub fn import_sites_csv(
        &mut self,
        csv_path: impl AsRef<Path>,
        persona_name: &str,
        category: &str,
    ) -> (usize, usize, Vec<String>) {
        if !self.personas.contains_key(persona_name) {
            return (
                0,
                0,
                vec![format!("Persona '{persona_name}' not found")],
            );
        }
        if !SITE_CATEGORIES.contains(&category) {
            return (0, 0, vec![format!("Invalid category '{category}'")]);
        }

        let mut errors = Vec::new();
        let mut added = 0usize;
        let mut skipped = 0usize;

        let file = match fs::File::open(csv_path.as_ref()) {
            Ok(f) => f,
            Err(exc) => {
                return (0, 0, vec![format!("CSV read error: {exc}")]);
            }
        };
        let mut reader = csv::ReaderBuilder::new()
            .flexible(true)
            .from_reader(file);
        let headers: Vec<String> = match reader.headers() {
            Ok(h) => h.iter().map(|n| n.trim().to_lowercase()).collect(),
            Err(exc) => return (0, 0, vec![format!("CSV read error: {exc}")]),
        };

        let mut rows: Vec<csv::StringRecord> = Vec::new();
        for rec in reader.records() {
            match rec {
                Ok(r) => rows.push(r),
                Err(exc) => errors.push(format!("CSV read error: {exc}")),
            }
        }

        {
            let persona = self.personas.get_mut(persona_name).unwrap();
            let mut existing_urls = existing_set(persona, category);

            for (idx, row) in rows.iter().enumerate() {
                let row_num = idx + 2;
                let map = row_map(&headers, row);

                if category == "search_queries" {
                    let value = first_nonempty(&map, &["query", "url", "site"]);
                    if value.is_empty() {
                        errors.push(format!("Row {row_num}: empty query"));
                        continue;
                    }
                    if existing_urls.contains(&value) {
                        skipped += 1;
                        continue;
                    }
                    persona.search_queries.push(value.clone());
                    existing_urls.insert(value);
                    added += 1;
                } else if category == "restricted_geo_sites" {
                    let url = first_nonempty(&map, &["url", "site"]);
                    let cc = first_nonempty(&map, &["country_code", "cc"]);
                    let label = first_nonempty(&map, &["label", "description"]);
                    if url.is_empty() {
                        errors.push(format!("Row {row_num}: empty url"));
                        continue;
                    }
                    if existing_urls.contains(&url) {
                        skipped += 1;
                        continue;
                    }
                    persona.restricted_geo_sites.push(serde_json::json!({
                        "url": url,
                        "country_code": cc,
                        "label": label,
                    }));
                    existing_urls.insert(url);
                    added += 1;
                } else {
                    let url = first_nonempty(&map, &["url", "site"]);
                    if url.is_empty() {
                        errors.push(format!("Row {row_num}: empty url"));
                        continue;
                    }
                    if existing_urls.contains(&url) {
                        skipped += 1;
                        continue;
                    }
                    match category {
                        "normal_sites" => persona.normal_sites.push(url.clone()),
                        "tls_test_sites" => persona.tls_test_sites.push(url.clone()),
                        "phish_test_sites" => persona.phish_test_sites.push(url.clone()),
                        "ai_sites" => persona.ai_sites.push(url.clone()),
                        _ => {}
                    }
                    existing_urls.insert(url);
                    added += 1;
                }
            }
        }

        if added > 0 {
            if let Some(persona) = self.personas.get(persona_name).cloned() {
                if let Err(exc) = self.save_persona(persona) {
                    errors.push(format!("CSV read error: {exc}"));
                }
            }
        }

        (added, skipped, errors)
    }
}

fn existing_set(persona: &Persona, category: &str) -> std::collections::HashSet<String> {
    match category {
        "search_queries" => persona.search_queries.iter().cloned().collect(),
        "restricted_geo_sites" => persona
            .restricted_geo_sites
            .iter()
            .map(Persona::geo_url)
            .collect(),
        "normal_sites" => persona.normal_sites.iter().cloned().collect(),
        "tls_test_sites" => persona.tls_test_sites.iter().cloned().collect(),
        "phish_test_sites" => persona.phish_test_sites.iter().cloned().collect(),
        "ai_sites" => persona.ai_sites.iter().cloned().collect(),
        _ => Default::default(),
    }
}

fn row_map(headers: &[String], row: &csv::StringRecord) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    for (idx, header) in headers.iter().enumerate() {
        if header.is_empty() {
            continue;
        }
        let value = row.get(idx).unwrap_or("").trim().to_string();
        map.insert(header.clone(), value);
    }
    map
}

fn first_nonempty(map: &std::collections::HashMap<String, String>, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = map.get(*key) {
            if !value.is_empty() {
                return value.clone();
            }
        }
    }
    String::new()
}
