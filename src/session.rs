//! RunSession: manages one active traffic generation run.

use crate::behavior::BehaviorEngine;
use crate::browser::BrowserManager;
use crate::config::ConfigManager;
use crate::executor::ActionExecutor;
use crate::helpers::hostname_of;
use crate::logging::{EventLogger, ScreenshotManager, SummaryLogger};
use crate::models::{
    AppState, BehaviorIntensity, FeatureFlags, Persona, PrivateApp, ResultType, RunMode,
    RuntimeStatus,
};
use crate::state::StateMachine;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct RunSession {
    pub persona: Persona,
    pub run_mode: RunMode,
    pub intensity: BehaviorIntensity,
    pub flags: FeatureFlags,
    pub private_apps: Vec<PrivateApp>,
    pub page_timeout_ms: u64,
    pub max_actions_before_restart: u64,
    pub relaunch_retries: u64,
    pub root: std::path::PathBuf,
    pub safe_prompts: Vec<crate::models::SafePrompt>,
    pub malware_tests: Vec<crate::models::MalwareTest>,
    pub sm: Arc<StateMachine>,
    pub status: Arc<Mutex<RuntimeStatus>>,
    stop: Arc<AtomicBool>,
}

impl RunSession {
    pub fn new(
        persona: Persona,
        run_mode: RunMode,
        intensity: BehaviorIntensity,
        flags: FeatureFlags,
        private_apps: Vec<PrivateApp>,
        config: &ConfigManager,
    ) -> Self {
        let status = RuntimeStatus {
            persona_name: persona.display_name.clone(),
            ..RuntimeStatus::default()
        };
        Self {
            persona,
            run_mode,
            intensity,
            flags,
            private_apps,
            page_timeout_ms: config.page_timeout_ms(),
            max_actions_before_restart: config.max_actions_before_browser_restart(),
            relaunch_retries: config.browser_relaunch_retry_count(),
            root: config.root.clone(),
            safe_prompts: config.safe_prompts.clone(),
            malware_tests: config.malware_tests.clone(),
            sm: Arc::new(StateMachine::new()),
            status: Arc::new(Mutex::new(status)),
            stop: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn stop_flag(&self) -> Arc<AtomicBool> {
        self.stop.clone()
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    fn update_status(
        &self,
        state: Option<AppState>,
        action: &str,
        current_url: &str,
        last_result: &str,
        elapsed: Option<f64>,
    ) {
        let mut status = self.status.lock();
        if let Some(state) = state {
            status.state = state;
        }
        if !action.is_empty() {
            status.current_action = action.to_string();
        }
        if !current_url.is_empty() {
            status.current_url = current_url.to_string();
        }
        if !last_result.is_empty() {
            status.last_result = last_result.to_string();
        }
        if let Some(elapsed) = elapsed {
            status.elapsed_seconds = elapsed;
        }
    }

    pub async fn run(&self) {
        if !self.sm.transition(AppState::Starting) {
            return;
        }
        self.update_status(
            Some(AppState::Starting),
            "Launching browser...",
            "",
            "",
            None,
        );

        let event_logger = EventLogger::new(self.root.join("logs"));
        let summary_logger = SummaryLogger::new(self.root.join("logs"));
        let screenshot_mgr = ScreenshotManager::new(self.root.join("screenshots"));

        let mut browser = BrowserManager::new(self.page_timeout_ms);
        if let Err(exc) = browser.launch().await {
            event_logger.log_error(&format!("Browser launch failed: {exc}"), Some(&exc.to_string()));
            self.sm.force(AppState::Error);
            self.update_status(
                Some(AppState::Error),
                &format!("Launch failed: {exc}"),
                "",
                "",
                None,
            );
            return;
        }

        if !self.sm.transition(AppState::Running) {
            browser.close().await;
            return;
        }

        self.update_status(Some(AppState::Running), "Running", "", "", None);
        let start_time = Instant::now();

        let mut behavior = BehaviorEngine::new(
            self.persona.clone(),
            self.run_mode,
            self.intensity,
            self.flags.clone(),
            self.private_apps.clone(),
            self.safe_prompts.clone(),
            self.malware_tests.clone(),
        );

        let mut action_count_since_restart = 0u64;
        let mut domains: HashSet<String> = HashSet::new();

        while !self.stop.load(Ordering::SeqCst) {
            let plan = behavior.build_action_plan();
            let preview: String = plan.target_url.chars().take(60).collect();
            self.update_status(
                None,
                &format!("{} → {}", plan.action_label, preview),
                &plan.target_url,
                "",
                None,
            );

            let result = {
                let mut executor =
                    ActionExecutor::new(&mut browser, self.persona.behavior.clone(), &screenshot_mgr);
                executor.execute(plan).await
            };

            {
                let mut status = self.status.lock();
                status.actions_completed += 1;
                if result.result_type == ResultType::Blocked {
                    status.blocked_count += 1;
                } else if result.result_type == ResultType::Warning {
                    status.warning_count += 1;
                } else if result.result_type.is_failure() {
                    status.failure_count += 1;
                }
            }
            action_count_since_restart += 1;

            if let Some(domain) = hostname_of(&result.final_url) {
                domains.insert(domain);
            }

            event_logger.log_event(&self.persona.name, &result);
            self.update_status(
                None,
                "",
                &result.final_url,
                result.result_type.as_str(),
                Some(start_time.elapsed().as_secs_f64()),
            );

            if action_count_since_restart >= self.max_actions_before_restart {
                self.update_status(None, "Restarting browser...", "", "", None);
                browser.close_extra_tabs().await;
                if let Err(exc) = browser.restart().await {
                    event_logger.log_error(&format!("Action loop error: {exc}"), Some(&exc.to_string()));
                    if self.sm.transition(AppState::Recovering) {
                        self.update_status(
                            Some(AppState::Recovering),
                            "Recovering browser...",
                            "",
                            "",
                            None,
                        );
                        let mut recovered = false;
                        for _ in 0..self.relaunch_retries {
                            match browser.restart().await {
                                Ok(()) => {
                                    recovered = true;
                                    break;
                                }
                                Err(_) => tokio::time::sleep(Duration::from_secs(2)).await,
                            }
                        }
                        if recovered {
                            self.sm.transition(AppState::Running);
                            self.update_status(Some(AppState::Running), "Recovered", "", "", None);
                            action_count_since_restart = 0;
                        } else {
                            self.sm.force(AppState::Error);
                            self.update_status(
                                Some(AppState::Error),
                                "Unrecoverable browser failure",
                                "",
                                "",
                                None,
                            );
                            break;
                        }
                    }
                } else {
                    self.status.lock().browser_restart_count += 1;
                    action_count_since_restart = 0;
                }
            }
        }

        self.sm.transition(AppState::Stopping);
        self.update_status(Some(AppState::Stopping), "Stopping...", "", "", None);

        let snapshot = self.status.lock().clone();
        summary_logger.write_summary(&snapshot, &domains);
        browser.close().await;

        self.sm.transition(AppState::Stopped);
        self.update_status(Some(AppState::Stopped), "Stopped", "", "", None);
    }
}
