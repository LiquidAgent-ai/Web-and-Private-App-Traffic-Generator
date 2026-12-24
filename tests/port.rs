use persona_traffic_generator::classifier::{classify_private_app, classify_result, should_screenshot};
use persona_traffic_generator::config::ConfigManager;
use persona_traffic_generator::models::{
    category_display, BehaviorIntensity, BehaviorType, FeatureFlags, NavResult, Persona, PrivateApp,
    ResultType, RunMode,
};
use persona_traffic_generator::state::StateMachine;
use persona_traffic_generator::behavior::BehaviorEngine;
use std::fs;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn loads_existing_persona_configs() {
    let mut cfg = ConfigManager::new(repo_root());
    cfg.load_all();
    let names = cfg.persona_names();
    for expected in [
        "contractor",
        "doctors",
        "it_admin",
        "marketing",
        "nurse",
        "radiology",
    ] {
        assert!(names.iter().any(|n| n == expected), "missing persona {expected}");
        let persona = cfg.get_persona(expected).unwrap();
        assert!(!persona.normal_sites.is_empty());
        assert!(!persona.display_name.is_empty());
    }
    assert!(!cfg.private_apps.is_empty());
    assert!(!cfg.safe_prompts.is_empty());
    assert_eq!(cfg.malware_tests.len(), 4);
    assert_eq!(cfg.global_settings.page_timeout_ms, 30000);
}

#[test]
fn private_app_url_matches_python() {
    let https = PrivateApp {
        fqdn: "ehr.lab.local".into(),
        port: 443,
        landing_path: "/".into(),
        ..PrivateApp::default()
    };
    assert_eq!(https.url(), "https://ehr.lab.local/");

    let custom = PrivateApp {
        fqdn: "admin.lab.local".into(),
        port: 8443,
        landing_path: "/admin".into(),
        ..PrivateApp::default()
    };
    assert_eq!(custom.url(), "https://admin.lab.local:8443/admin");

    let http = PrivateApp {
        fqdn: "intranet.lab.local".into(),
        port: 80,
        landing_path: "home".into(),
        ..PrivateApp::default()
    };
    assert_eq!(http.url(), "http://intranet.lab.local/home");
}

#[test]
fn classifier_detects_block_timeout_and_dns() {
    let blocked = classify_result(
        &NavResult {
            title: "Access Denied".into(),
            status: 200,
            ..NavResult::default()
        },
        "Internet Security by Zscaler",
    );
    assert_eq!(blocked, ResultType::Blocked);

    let timeout = classify_result(
        &NavResult {
            error: Some("Navigation timeout of 30000 ms exceeded".into()),
            ..NavResult::default()
        },
        "",
    );
    assert_eq!(timeout, ResultType::Timeout);

    let dns = classify_result(
        &NavResult {
            error: Some("net::ERR_NAME_NOT_RESOLVED".into()),
            ..NavResult::default()
        },
        "",
    );
    assert_eq!(dns, ResultType::DnsFailure);

    let allowed = classify_result(
        &NavResult {
            title: "Example".into(),
            status: 200,
            ..NavResult::default()
        },
        "hello world",
    );
    assert_eq!(allowed, ResultType::Allowed);
    assert!(should_screenshot(ResultType::Blocked));
    assert!(!should_screenshot(ResultType::Allowed));
}

#[test]
fn private_app_title_mismatch_is_warning() {
    let rt = classify_private_app(
        &NavResult {
            title: "Welcome".into(),
            status: 200,
            ..NavResult::default()
        },
        "ok",
        "EHR",
        true,
    );
    assert_eq!(rt, ResultType::Warning);
}

#[test]
fn state_machine_follows_lifecycle() {
    let sm = StateMachine::new();
    assert!(sm.transition(persona_traffic_generator::models::AppState::Starting));
    assert!(sm.transition(persona_traffic_generator::models::AppState::Running));
    assert!(!sm.transition(persona_traffic_generator::models::AppState::Idle));
    assert!(sm.transition(persona_traffic_generator::models::AppState::Stopping));
    assert!(sm.transition(persona_traffic_generator::models::AppState::Stopped));
}

#[test]
fn public_only_mode_stays_normal() {
    let mut cfg = ConfigManager::new(repo_root());
    cfg.load_all();
    let persona = cfg.get_persona("nurse").cloned().unwrap();
    let mut engine = BehaviorEngine::new(
        persona,
        RunMode::PublicOnly,
        BehaviorIntensity::Aggressive,
        FeatureFlags::default(),
        cfg.private_apps.clone(),
        cfg.safe_prompts.clone(),
        cfg.malware_tests.clone(),
    );
    for _ in 0..25 {
        assert_eq!(engine.select_behavior_type(), BehaviorType::Normal);
    }
}

#[test]
fn csv_import_adds_and_skips_duplicates() {
    let tmp = tempfile_dir();
    copy_dir(&repo_root().join("config"), &tmp.join("config"));
    let mut cfg = ConfigManager::new(&tmp);
    cfg.load_all();
    let before = cfg.get_persona("nurse").unwrap().normal_sites.len();
    let (added, skipped, errors) = cfg.import_sites_csv(
        repo_root().join("config/sample_sites_import.csv"),
        "nurse",
        "normal_sites",
    );
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(added, 5);
    assert_eq!(skipped, 0);
    let after = cfg.get_persona("nurse").unwrap().normal_sites.len();
    assert_eq!(after, before + 5);

    let (added2, skipped2, _) = cfg.import_sites_csv(
        repo_root().join("config/sample_sites_import.csv"),
        "nurse",
        "normal_sites",
    );
    assert_eq!(added2, 0);
    assert_eq!(skipped2, 5);
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn category_display_matches_python_title_case() {
    assert_eq!(category_display("normal_sites"), "Normal Sites");
    assert_eq!(category_display("restricted_geo_sites"), "Restricted Geo Sites");
    assert_eq!(category_display("tls_test_sites"), "Tls Test Sites");
    assert_eq!(category_display("ai_sites"), "Ai Sites");
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "persona-traffic-test-{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn copy_dir(src: &PathBuf, dst: &PathBuf) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let entry = entry.unwrap();
        let to = dst.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).unwrap();
        }
    }
}

#[allow(dead_code)]
fn _persona_type_check(p: Persona) -> String {
    p.name
}
