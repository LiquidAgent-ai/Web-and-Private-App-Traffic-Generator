//! Executes action plans against the browser and returns results.

use crate::browser::BrowserManager;
use crate::classifier::{classify_private_app, classify_result, should_screenshot};
use crate::helpers::{choose, dwell_bounds, rand_float_range, weighted_index};
use crate::logging::ScreenshotManager;
use crate::models::{ActionPlan, ActionResult, PersonaBehavior, ResultType};
use std::time::Duration;

pub struct ActionExecutor<'a> {
    pub browser: &'a mut BrowserManager,
    pub persona_behavior: PersonaBehavior,
    pub screenshot_mgr: &'a ScreenshotManager,
}

impl<'a> ActionExecutor<'a> {
    pub fn new(
        browser: &'a mut BrowserManager,
        persona_behavior: PersonaBehavior,
        screenshot_mgr: &'a ScreenshotManager,
    ) -> Self {
        Self {
            browser,
            persona_behavior,
            screenshot_mgr,
        }
    }

    pub async fn execute(&mut self, plan: ActionPlan) -> ActionResult {
        let result = if plan.action_label == "search" {
            self.execute_search(&plan).await
        } else if plan.is_private_app {
            self.execute_private_app(&plan).await
        } else {
            self.execute_browse(&plan).await
        };
        match result {
            Ok(r) => r,
            Err(exc) => ActionResult {
                action_plan: Some(plan.clone()),
                result_type: ResultType::LoadFailure,
                final_url: plan.target_url.clone(),
                notes: format!("Exception: {exc}"),
                ..ActionResult::default()
            },
        }
    }

    async fn execute_browse(&mut self, plan: &ActionPlan) -> anyhow::Result<ActionResult> {
        let nav = self.browser.goto(&plan.target_url).await;
        let page_text = self.browser.page_text_sample(2000).await;
        let mut rt = classify_result(&nav, &page_text);

        self.dwell().await;
        self.browser.scroll_random().await;

        let mut depth = 0;
        if rt == ResultType::Allowed && plan.max_depth > 0 {
            depth = self.click_traverse(plan.max_depth).await;
        }

        let mut result = ActionResult {
            action_plan: Some(plan.clone()),
            result_type: rt,
            final_url: if nav.url.is_empty() {
                plan.target_url.clone()
            } else {
                nav.url.clone()
            },
            page_title: nav.title.clone(),
            latency_ms: nav.latency_ms,
            click_depth: depth,
            requires_screenshot: should_screenshot(rt),
            ..ActionResult::default()
        };

        if result.requires_screenshot {
            let path = self.screenshot_mgr.capture_path(&plan.action_label);
            self.browser.screenshot(&path).await;
            result.screenshot_path = Some(path);
        }
        rt = result.result_type;
        let _ = rt;
        Ok(result)
    }

    async fn execute_search(&mut self, plan: &ActionPlan) -> anyhow::Result<ActionResult> {
        let query = plan
            .search_query
            .clone()
            .unwrap_or_else(|| "test".into());
        let mut nav = if rand::random::<bool>() {
            self.browser.search_google(&query).await
        } else {
            self.browser.search_bing(&query).await
        };

        let page_text = self.browser.page_text_sample(2000).await;
        let mut rt = classify_result(&nav, &page_text);
        self.dwell().await;

        let mut depth = 0;
        if rt == ResultType::Allowed {
            let links = self.browser.get_links().await;
            let content_links: Vec<_> = links
                .into_iter()
                .filter(|l| {
                    l.href.starts_with("http")
                        && !l.href.contains("google")
                        && !l.href.contains("bing")
                        && !l.href.contains("microsoft")
                        && l.text.len() > 5
                })
                .collect();
            let limit = content_links.len().min(8);
            if limit > 0 {
                if let Some(chosen) = choose(&content_links[..limit]) {
                    let nav2 = self.browser.click_link(&chosen.href).await;
                    let page_text2 = self.browser.page_text_sample(2000).await;
                    rt = classify_result(&nav2, &page_text2);
                    nav = nav2;
                    depth = 1;
                    self.dwell().await;
                }
            }
        }

        let mut result = ActionResult {
            action_plan: Some(plan.clone()),
            result_type: rt,
            final_url: nav.url.clone(),
            page_title: nav.title.clone(),
            latency_ms: nav.latency_ms,
            click_depth: depth,
            notes: format!("Query: {query}"),
            requires_screenshot: should_screenshot(rt),
            ..ActionResult::default()
        };
        if result.requires_screenshot {
            let label: String = query.chars().take(20).collect();
            let path = self
                .screenshot_mgr
                .capture_path(&format!("search_{label}"));
            self.browser.screenshot(&path).await;
            result.screenshot_path = Some(path);
        }
        Ok(result)
    }

    async fn execute_private_app(&mut self, plan: &ActionPlan) -> anyhow::Result<ActionResult> {
        let app = plan.private_app.as_ref();
        let nav = self.browser.goto(&plan.target_url).await;
        let page_text = self.browser.page_text_sample(2000).await;

        let mut sel_present = true;
        if let Some(app) = app {
            if !app.expected_selector.is_empty() {
                sel_present = self.browser.has_selector(&app.expected_selector).await;
            }
        }

        let rt = classify_private_app(
            &nav,
            &page_text,
            app.map(|a| a.expected_title_substring.as_str()).unwrap_or(""),
            sel_present,
        );

        let app_name = app.map(|a| a.name.as_str()).unwrap_or("unknown");
        let mut result = ActionResult {
            action_plan: Some(plan.clone()),
            result_type: rt,
            final_url: if nav.url.is_empty() {
                plan.target_url.clone()
            } else {
                nav.url.clone()
            },
            page_title: nav.title.clone(),
            latency_ms: nav.latency_ms,
            notes: format!("Private app: {app_name}"),
            requires_screenshot: should_screenshot(rt),
            ..ActionResult::default()
        };
        if result.requires_screenshot {
            let path = self
                .screenshot_mgr
                .capture_path(&format!("priv_{}", app.map(|a| a.name.as_str()).unwrap_or("app")));
            self.browser.screenshot(&path).await;
            result.screenshot_path = Some(path);
        }
        Ok(result)
    }

    async fn dwell(&self) {
        let bucket = weighted_index(&[50, 35, 15]).unwrap_or(0);
        let (lo, hi) = match bucket {
            0 => dwell_bounds(&self.persona_behavior.dwell_short_seconds, (4.0, 12.0)),
            1 => dwell_bounds(&self.persona_behavior.dwell_medium_seconds, (15.0, 45.0)),
            _ => dwell_bounds(&self.persona_behavior.dwell_long_seconds, (45.0, 120.0)),
        };
        tokio::time::sleep(Duration::from_secs_f64(rand_float_range(lo, hi))).await;
    }

    async fn click_traverse(&mut self, max_depth: i32) -> i32 {
        let mut depth = 0;
        for _ in 0..max_depth {
            let links = self.browser.get_links().await;
            let good: Vec<_> = links
                .into_iter()
                .filter(|l| {
                    let href = l.href.to_lowercase();
                    l.href.starts_with("http")
                        && !href.contains("login")
                        && !href.contains("logout")
                        && !href.contains("signin")
                        && !href.contains("signup")
                        && !href.contains("javascript:")
                        && !href.contains("mailto:")
                        && l.text.len() > 2
                })
                .collect();
            let limit = good.len().min(15);
            if limit == 0 {
                break;
            }
            let Some(chosen) = choose(&good[..limit]) else {
                break;
            };
            let nav = self.browser.click_link(&chosen.href).await;
            if nav.error.is_some() {
                break;
            }
            depth += 1;
            self.browser.scroll_random().await;
            self.dwell().await;
        }
        depth
    }
}
