//! Data models used throughout the application.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppState {
    Idle,
    Starting,
    Running,
    Stopping,
    Stopped,
    Error,
    Recovering,
}

impl AppState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "Idle",
            Self::Starting => "Starting",
            Self::Running => "Running",
            Self::Stopping => "Stopping",
            Self::Stopped => "Stopped",
            Self::Error => "Error",
            Self::Recovering => "Recovering",
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::Idle
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunMode {
    MixedRealistic,
    PublicOnly,
    PrivateAppFocus,
    PolicyChallenge,
}

impl RunMode {
    pub const ALL: [Self; 4] = [
        Self::MixedRealistic,
        Self::PublicOnly,
        Self::PrivateAppFocus,
        Self::PolicyChallenge,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::MixedRealistic => "Mixed Realistic",
            Self::PublicOnly => "Public Only",
            Self::PrivateAppFocus => "Private App Focus",
            Self::PolicyChallenge => "Policy Challenge Focus",
        }
    }

    pub fn from_label(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|m| m.as_str() == value)
            .unwrap_or(Self::MixedRealistic)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BehaviorIntensity {
    Low,
    Medium,
    Aggressive,
}

impl BehaviorIntensity {
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::Aggressive];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::Aggressive => "Aggressive",
        }
    }

    pub fn from_label(value: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|i| i.as_str() == value)
            .unwrap_or(Self::Medium)
    }

    pub fn challenge_freq(self) -> (u32, u32) {
        match self {
            Self::Low => (20, 30),
            Self::Medium => (8, 12),
            Self::Aggressive => (4, 6),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BehaviorType {
    Normal,
    GrayArea,
    Violation,
}

impl BehaviorType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::GrayArea => "gray_area",
            Self::Violation => "violation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViolationCategory {
    Ai,
    RestrictedGeo,
    Tls,
    Phish,
    Malware,
    DeniedPrivateApp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultType {
    Allowed,
    Blocked,
    Warning,
    Redirected,
    Failed,
    Timeout,
    DnsFailure,
    LoadFailure,
    DownloadAllowed,
    DownloadBlocked,
}

impl ResultType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Blocked => "blocked",
            Self::Warning => "warning",
            Self::Redirected => "redirected",
            Self::Failed => "failed",
            Self::Timeout => "timeout",
            Self::DnsFailure => "dns_failure",
            Self::LoadFailure => "load_failure",
            Self::DownloadAllowed => "download_allowed",
            Self::DownloadBlocked => "download_blocked",
        }
    }

    pub fn is_failure(self) -> bool {
        matches!(
            self,
            Self::Failed | Self::LoadFailure | Self::Timeout | Self::DnsFailure
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureFlags {
    pub enable_ai_tests: bool,
    pub enable_restricted_geo_tests: bool,
    pub enable_tls_tests: bool,
    pub enable_phish_tests: bool,
    pub enable_malware_tests: bool,
    pub enable_private_app_tests: bool,
}

impl Default for FeatureFlags {
    fn default() -> Self {
        Self {
            enable_ai_tests: true,
            enable_restricted_geo_tests: true,
            enable_tls_tests: true,
            enable_phish_tests: true,
            enable_malware_tests: true,
            enable_private_app_tests: true,
        }
    }
}

fn default_true() -> bool {
    true
}
fn default_port() -> u16 {
    443
}
fn default_path() -> String {
    "/".into()
}
fn default_selector() -> String {
    "body".into()
}
fn default_weight() -> i32 {
    10
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivateApp {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub fqdn: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_path")]
    pub landing_path: String,
    #[serde(default)]
    pub expected_title_substring: String,
    #[serde(default = "default_selector")]
    pub expected_selector: String,
    #[serde(default)]
    pub allowed_personas: Vec<String>,
    #[serde(default = "default_weight")]
    pub weight: i32,
}

impl Default for PrivateApp {
    fn default() -> Self {
        Self {
            enabled: true,
            name: String::new(),
            fqdn: String::new(),
            port: 443,
            landing_path: "/".into(),
            expected_title_substring: String::new(),
            expected_selector: "body".into(),
            allowed_personas: Vec::new(),
            weight: 10,
        }
    }
}

impl PrivateApp {
    pub fn url(&self) -> String {
        let path = if self.landing_path.starts_with('/') {
            self.landing_path.clone()
        } else {
            format!("/{}", self.landing_path)
        };
        let scheme = if self.port == 80 { "http" } else { "https" };
        if (scheme == "https" && self.port == 443) || (scheme == "http" && self.port == 80) {
            format!("{scheme}://{}{path}", self.fqdn)
        } else {
            format!("{scheme}://{}:{}{path}", self.fqdn, self.port)
        }
    }
}

fn default_tab_open() -> f64 {
    0.15
}
fn default_external() -> f64 {
    0.30
}
fn default_search() -> f64 {
    0.20
}
fn default_revisit() -> f64 {
    0.12
}
fn default_depth() -> i32 {
    3
}
fn default_dwell_short() -> Vec<f64> {
    vec![4.0, 12.0]
}
fn default_dwell_medium() -> Vec<f64> {
    vec![15.0, 45.0]
}
fn default_dwell_long() -> Vec<f64> {
    vec![45.0, 120.0]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersonaBehavior {
    #[serde(default = "default_tab_open")]
    pub tab_open_chance: f64,
    #[serde(default = "default_external")]
    pub external_link_chance: f64,
    #[serde(default = "default_search")]
    pub search_engine_chance: f64,
    #[serde(default = "default_revisit")]
    pub revisit_chance: f64,
    #[serde(default = "default_depth")]
    pub max_click_depth: i32,
    #[serde(default = "default_dwell_short")]
    pub dwell_short_seconds: Vec<f64>,
    #[serde(default = "default_dwell_medium")]
    pub dwell_medium_seconds: Vec<f64>,
    #[serde(default = "default_dwell_long")]
    pub dwell_long_seconds: Vec<f64>,
}

impl Default for PersonaBehavior {
    fn default() -> Self {
        Self {
            tab_open_chance: 0.15,
            external_link_chance: 0.30,
            search_engine_chance: 0.20,
            revisit_chance: 0.12,
            max_click_depth: 3,
            dwell_short_seconds: default_dwell_short(),
            dwell_medium_seconds: default_dwell_medium(),
            dwell_long_seconds: default_dwell_long(),
        }
    }
}

fn default_weights() -> HashMap<String, i32> {
    HashMap::from([
        ("normal".into(), 75),
        ("gray_area".into(), 15),
        ("violation".into(), 10),
    ])
}

fn default_nested_weights() -> HashMap<String, i32> {
    HashMap::from([
        ("ai".into(), 35),
        ("restricted_geo".into(), 25),
        ("phish".into(), 15),
        ("tls".into(), 15),
        ("malware".into(), 10),
    ])
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Persona {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_weights")]
    pub weights: HashMap<String, i32>,
    #[serde(default = "default_nested_weights")]
    pub nested_violation_weights: HashMap<String, i32>,
    #[serde(default)]
    pub behavior: PersonaBehavior,
    #[serde(default)]
    pub normal_sites: Vec<String>,
    #[serde(default)]
    pub restricted_geo_sites: Vec<Value>,
    #[serde(default)]
    pub tls_test_sites: Vec<String>,
    #[serde(default)]
    pub phish_test_sites: Vec<String>,
    #[serde(default)]
    pub ai_sites: Vec<String>,
    #[serde(default)]
    pub search_queries: Vec<String>,
    #[serde(default)]
    pub private_app_preferences: Vec<String>,
    #[serde(default)]
    pub private_app_denied_tests: Vec<String>,
}

impl Persona {
    pub fn geo_url(site: &Value) -> String {
        if let Some(s) = site.as_str() {
            s.to_string()
        } else {
            site.get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        }
    }

    pub fn to_saved_json(&self) -> Value {
        serde_json::json!({
            "name": self.name,
            "display_name": self.display_name,
            "description": self.description,
            "weights": self.weights,
            "nested_violation_weights": self.nested_violation_weights,
            "behavior": {
                "tab_open_chance": self.behavior.tab_open_chance,
                "external_link_chance": self.behavior.external_link_chance,
                "search_engine_chance": self.behavior.search_engine_chance,
                "revisit_chance": self.behavior.revisit_chance,
                "max_click_depth": self.behavior.max_click_depth,
                "dwell_short_seconds": self.behavior.dwell_short_seconds,
                "dwell_medium_seconds": self.behavior.dwell_medium_seconds,
                "dwell_long_seconds": self.behavior.dwell_long_seconds,
            },
            "normal_sites": self.normal_sites,
            "restricted_geo_sites": self.restricted_geo_sites,
            "tls_test_sites": self.tls_test_sites,
            "phish_test_sites": self.phish_test_sites,
            "ai_sites": self.ai_sites,
            "search_queries": self.search_queries,
            "private_app_preferences": self.private_app_preferences,
            "private_app_denied_tests": self.private_app_denied_tests,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafePrompt {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub persona: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MalwareTest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct ActionPlan {
    pub behavior_type: BehaviorType,
    pub category: String,
    pub target_url: String,
    pub max_depth: i32,
    pub action_label: String,
    pub is_private_app: bool,
    pub private_app: Option<PrivateApp>,
    pub search_query: Option<String>,
    pub prompt_text: Option<String>,
}

impl Default for ActionPlan {
    fn default() -> Self {
        Self {
            behavior_type: BehaviorType::Normal,
            category: "normal".into(),
            target_url: String::new(),
            max_depth: 2,
            action_label: String::new(),
            is_private_app: false,
            private_app: None,
            search_query: None,
            prompt_text: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActionResult {
    pub action_plan: Option<ActionPlan>,
    pub result_type: ResultType,
    pub final_url: String,
    pub page_title: String,
    pub latency_ms: i64,
    pub click_depth: i32,
    pub notes: String,
    pub requires_screenshot: bool,
    pub screenshot_path: Option<String>,
}

impl Default for ActionResult {
    fn default() -> Self {
        Self {
            action_plan: None,
            result_type: ResultType::Allowed,
            final_url: String::new(),
            page_title: String::new(),
            latency_ms: 0,
            click_depth: 0,
            notes: String::new(),
            requires_screenshot: false,
            screenshot_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct RuntimeStatus {
    #[serde(serialize_with = "serialize_state")]
    pub state: AppState,
    pub persona_name: String,
    pub current_url: String,
    pub current_action: String,
    pub last_result: String,
    pub actions_completed: u64,
    pub blocked_count: u64,
    pub warning_count: u64,
    pub failure_count: u64,
    pub elapsed_seconds: f64,
    pub browser_restart_count: u64,
}

fn serialize_state<S: serde::Serializer>(state: &AppState, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(state.as_str())
}

impl Default for RuntimeStatus {
    fn default() -> Self {
        Self {
            state: AppState::Idle,
            persona_name: String::new(),
            current_url: String::new(),
            current_action: String::new(),
            last_result: String::new(),
            actions_completed: 0,
            blocked_count: 0,
            warning_count: 0,
            failure_count: 0,
            elapsed_seconds: 0.0,
            browser_restart_count: 0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct NavResult {
    pub url: String,
    pub title: String,
    pub status: i64,
    pub error: Option<String>,
    pub latency_ms: i64,
}

#[derive(Debug, Clone, Default)]
pub struct PageLink {
    pub href: String,
    pub text: String,
}

pub const SITE_CATEGORIES: [&str; 6] = [
    "normal_sites",
    "restricted_geo_sites",
    "tls_test_sites",
    "phish_test_sites",
    "ai_sites",
    "search_queries",
];

pub fn category_display(category: &str) -> String {
    category
        .split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
