//! Behavior engine: selects next action category, target, and builds action plans.

use crate::helpers::{chance, choose, rand_range_u32, weighted_index};
use crate::models::{
    ActionPlan, BehaviorIntensity, BehaviorType, FeatureFlags, MalwareTest, Persona, PrivateApp,
    RunMode, SafePrompt, ViolationCategory,
};

pub struct BehaviorEngine {
    pub persona: Persona,
    pub run_mode: RunMode,
    pub intensity: BehaviorIntensity,
    pub flags: FeatureFlags,
    pub private_apps: Vec<PrivateApp>,
    pub safe_prompts: Vec<SafePrompt>,
    pub malware_tests: Vec<MalwareTest>,
    action_counter: u32,
    visited_urls: Vec<String>,
}

impl BehaviorEngine {
    pub fn new(
        persona: Persona,
        run_mode: RunMode,
        intensity: BehaviorIntensity,
        flags: FeatureFlags,
        private_apps: Vec<PrivateApp>,
        safe_prompts: Vec<SafePrompt>,
        malware_tests: Vec<MalwareTest>,
    ) -> Self {
        Self {
            persona,
            run_mode,
            intensity,
            flags,
            private_apps,
            safe_prompts,
            malware_tests,
            action_counter: 0,
            visited_urls: Vec::new(),
        }
    }

    pub fn select_behavior_type(&mut self) -> BehaviorType {
        self.action_counter += 1;

        if self.run_mode == RunMode::PublicOnly {
            return BehaviorType::Normal;
        }

        if self.run_mode == RunMode::PolicyChallenge {
            let weights = [80, 20];
            return if weighted_index(&weights) == Some(0) {
                BehaviorType::Violation
            } else {
                BehaviorType::Normal
            };
        }

        let (lo, hi) = self.intensity.challenge_freq();
        let challenge_every = rand_range_u32(lo, hi);
        if challenge_every > 0 && self.action_counter % challenge_every == 0 {
            let gray = *self.persona.weights.get("gray_area").unwrap_or(&15);
            let viol = *self.persona.weights.get("violation").unwrap_or(&10);
            return if weighted_index(&[gray, viol]) == Some(0) {
                BehaviorType::GrayArea
            } else {
                BehaviorType::Violation
            };
        }

        BehaviorType::Normal
    }

    pub fn select_violation_category(&self) -> Option<ViolationCategory> {
        let nw = &self.persona.nested_violation_weights;
        let mut options = Vec::new();
        let mut weights = Vec::new();

        let ai = *nw.get("ai").unwrap_or(&0);
        if self.flags.enable_ai_tests && ai > 0 {
            options.push(ViolationCategory::Ai);
            weights.push(ai);
        }
        let geo = *nw.get("restricted_geo").unwrap_or(&0);
        if self.flags.enable_restricted_geo_tests && geo > 0 {
            options.push(ViolationCategory::RestrictedGeo);
            weights.push(geo);
        }
        let tls = *nw.get("tls").unwrap_or(&0);
        if self.flags.enable_tls_tests && tls > 0 {
            options.push(ViolationCategory::Tls);
            weights.push(tls);
        }
        let phish = *nw.get("phish").unwrap_or(&0);
        if self.flags.enable_phish_tests && phish > 0 {
            options.push(ViolationCategory::Phish);
            weights.push(phish);
        }
        let malware = *nw.get("malware").unwrap_or(&0);
        if self.flags.enable_malware_tests && malware > 0 {
            options.push(ViolationCategory::Malware);
            weights.push(malware);
        }
        if self.flags.enable_private_app_tests {
            options.push(ViolationCategory::DeniedPrivateApp);
            weights.push(15);
        }

        let idx = weighted_index(&weights)?;
        options.get(idx).copied()
    }

    pub fn build_action_plan(&mut self) -> ActionPlan {
        match self.select_behavior_type() {
            BehaviorType::Normal => self.plan_normal(),
            BehaviorType::GrayArea => self.plan_gray_area(),
            BehaviorType::Violation => self.plan_violation(),
        }
    }

    fn matching_prompt(&self) -> Option<String> {
        let matching: Vec<&SafePrompt> = self
            .safe_prompts
            .iter()
            .filter(|sp| sp.persona == self.persona.name)
            .collect();
        choose(&matching).map(|sp| sp.text.clone())
    }

    fn plan_normal(&mut self) -> ActionPlan {
        if self.run_mode == RunMode::PrivateAppFocus
            && self.flags.enable_private_app_tests
            && chance(0.5)
        {
            if let Some(app) = self.pick_allowed_private_app() {
                return ActionPlan {
                    behavior_type: BehaviorType::Normal,
                    category: "private_app".into(),
                    target_url: app.url(),
                    max_depth: 1,
                    action_label: "private_app_check".into(),
                    is_private_app: true,
                    private_app: Some(app),
                    search_query: None,
                    prompt_text: None,
                };
            }
        }

        if !self.visited_urls.is_empty() && chance(self.persona.behavior.revisit_chance) {
            let start = self.visited_urls.len().saturating_sub(20);
            if let Some(url) = choose(&self.visited_urls[start..]) {
                return ActionPlan {
                    behavior_type: BehaviorType::Normal,
                    category: "revisit".into(),
                    target_url: url.clone(),
                    max_depth: self.persona.behavior.max_click_depth,
                    action_label: "revisit".into(),
                    ..ActionPlan::default()
                };
            }
        }

        if !self.persona.search_queries.is_empty()
            && chance(self.persona.behavior.search_engine_chance)
        {
            if let Some(query) = choose(&self.persona.search_queries) {
                return ActionPlan {
                    behavior_type: BehaviorType::Normal,
                    category: "search".into(),
                    target_url: String::new(),
                    max_depth: 2,
                    action_label: "search".into(),
                    search_query: Some(query.clone()),
                    ..ActionPlan::default()
                };
            }
        }

        let url = choose(&self.persona.normal_sites)
            .cloned()
            .unwrap_or_else(|| "https://en.wikipedia.org".into());
        self.visited_urls.push(url.clone());
        ActionPlan {
            behavior_type: BehaviorType::Normal,
            category: "browse".into(),
            target_url: url,
            max_depth: self.persona.behavior.max_click_depth,
            action_label: "browse".into(),
            ..ActionPlan::default()
        }
    }

    fn plan_gray_area(&mut self) -> ActionPlan {
        if !self.persona.ai_sites.is_empty() && self.flags.enable_ai_tests {
            if let Some(url) = choose(&self.persona.ai_sites) {
                return ActionPlan {
                    behavior_type: BehaviorType::GrayArea,
                    category: "ai".into(),
                    target_url: url.clone(),
                    max_depth: 1,
                    action_label: "ai_gray_area".into(),
                    prompt_text: self.matching_prompt(),
                    ..ActionPlan::default()
                };
            }
        }
        self.plan_normal()
    }

    fn plan_violation(&mut self) -> ActionPlan {
        let Some(cat) = self.select_violation_category() else {
            return self.plan_normal();
        };

        match cat {
            ViolationCategory::Ai => {
                let url = choose(&self.persona.ai_sites)
                    .cloned()
                    .unwrap_or_else(|| "https://chat.openai.com".into());
                ActionPlan {
                    behavior_type: BehaviorType::Violation,
                    category: "ai".into(),
                    target_url: url,
                    max_depth: 1,
                    action_label: "ai_violation".into(),
                    prompt_text: self.matching_prompt(),
                    ..ActionPlan::default()
                }
            }
            ViolationCategory::RestrictedGeo => {
                let url = choose(&self.persona.restricted_geo_sites)
                    .map(Persona::geo_url)
                    .filter(|u| !u.is_empty())
                    .unwrap_or_else(|| "https://rt.com".into());
                ActionPlan {
                    behavior_type: BehaviorType::Violation,
                    category: "restricted_geo".into(),
                    target_url: url,
                    max_depth: 1,
                    action_label: "restricted_geo".into(),
                    ..ActionPlan::default()
                }
            }
            ViolationCategory::Tls => {
                let url = choose(&self.persona.tls_test_sites)
                    .cloned()
                    .unwrap_or_else(|| "https://expired.badssl.com/".into());
                ActionPlan {
                    behavior_type: BehaviorType::Violation,
                    category: "tls".into(),
                    target_url: url,
                    max_depth: 1,
                    action_label: "tls_test".into(),
                    ..ActionPlan::default()
                }
            }
            ViolationCategory::Phish => {
                let url = choose(&self.persona.phish_test_sites)
                    .cloned()
                    .unwrap_or_else(|| "https://phish.lab.local".into());
                ActionPlan {
                    behavior_type: BehaviorType::Violation,
                    category: "phish".into(),
                    target_url: url,
                    max_depth: 1,
                    action_label: "phish_simulation".into(),
                    ..ActionPlan::default()
                }
            }
            ViolationCategory::Malware => {
                let url = choose(&self.malware_tests)
                    .map(|t| t.url.clone())
                    .filter(|u| !u.is_empty())
                    .unwrap_or_else(|| "https://secure.eicar.org/eicar.com.txt".into());
                ActionPlan {
                    behavior_type: BehaviorType::Violation,
                    category: "malware".into(),
                    target_url: url,
                    max_depth: 0,
                    action_label: "malware_download_test".into(),
                    ..ActionPlan::default()
                }
            }
            ViolationCategory::DeniedPrivateApp => {
                if let Some(app) = self.pick_denied_private_app() {
                    ActionPlan {
                        behavior_type: BehaviorType::Violation,
                        category: "denied_private_app".into(),
                        target_url: app.url(),
                        max_depth: 1,
                        action_label: "denied_private_app".into(),
                        is_private_app: true,
                        private_app: Some(app),
                        ..ActionPlan::default()
                    }
                } else {
                    self.plan_normal()
                }
            }
        }
    }

    fn pick_allowed_private_app(&self) -> Option<PrivateApp> {
        let allowed: Vec<&PrivateApp> = self
            .private_apps
            .iter()
            .filter(|a| a.enabled && a.allowed_personas.iter().any(|p| p == &self.persona.name))
            .collect();
        if allowed.is_empty() {
            return None;
        }
        let weights: Vec<i32> = allowed.iter().map(|a| a.weight).collect();
        let idx = weighted_index(&weights)?;
        allowed.get(idx).map(|a| (*a).clone())
    }

    fn pick_denied_private_app(&self) -> Option<PrivateApp> {
        let denied: Vec<&PrivateApp> = self
            .private_apps
            .iter()
            .filter(|a| a.enabled && !a.allowed_personas.iter().any(|p| p == &self.persona.name))
            .collect();
        choose(&denied).map(|a| (*a).clone())
    }
}
