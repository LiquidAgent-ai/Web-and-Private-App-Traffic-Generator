//! Browser manager: launch, navigate, click, scroll, screenshot via Chromium CDP.

use crate::helpers::rand_float_range;
use crate::models::{NavResult, PageLink};
use anyhow::anyhow;
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::handler::viewport::Viewport;
use chromiumoxide::page::{Page, ScreenshotParams};
use chromiumoxide::Handler;
use futures::StreamExt;
use std::path::Path;
use std::time::{Duration, Instant};
use tokio::task::JoinHandle;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

pub struct BrowserManager {
    timeout_ms: u64,
    browser: Option<Browser>,
    handler_task: Option<JoinHandle<()>>,
    page: Option<Page>,
}

impl BrowserManager {
    pub fn new(timeout_ms: u64) -> Self {
        Self {
            timeout_ms,
            browser: None,
            handler_task: None,
            page: None,
        }
    }

    pub async fn launch(&mut self) -> anyhow::Result<()> {
        match self.launch_with_sandbox(true).await {
            Ok(()) => Ok(()),
            Err(first) => {
                eprintln!("[BrowserManager] Launch with sandbox failed ({first}); retrying without sandbox");
                self.launch_with_sandbox(false).await
            }
        }
    }

    async fn launch_with_sandbox(&mut self, sandbox: bool) -> anyhow::Result<()> {
        self.close().await;
        let mut builder = BrowserConfig::builder()
            .with_head()
            .hide()
            .window_size(1280, 900)
            .viewport(Some(Viewport {
                width: 1280,
                height: 900,
                device_scale_factor: None,
                emulating_mobile: false,
                is_landscape: false,
                has_touch: false,
            }))
            .request_timeout(Duration::from_millis(self.timeout_ms.max(1000)))
            .arg("--disable-blink-features=AutomationControlled")
            .arg("--ignore-certificate-errors");
        if !sandbox {
            builder = builder.no_sandbox();
        }
        if let Some(path) = chrome_executable() {
            builder = builder.chrome_executable(path);
        }
        let config = builder.build().map_err(|e| anyhow!(e))?;
        let (browser, handler) = Browser::launch(config).await?;
        let handler_task = spawn_handler(handler);
        let page = browser.new_page("about:blank").await?;
        let _ = page.set_user_agent(USER_AGENT).await;
        self.browser = Some(browser);
        self.handler_task = Some(handler_task);
        self.page = Some(page);
        Ok(())
    }

    pub async fn close(&mut self) {
        if let Some(page) = self.page.take() {
            let _ = page.close().await;
        }
        if let Some(mut browser) = self.browser.take() {
            let _ = browser.close().await;
            let _ = browser.wait().await;
        }
        if let Some(task) = self.handler_task.take() {
            task.abort();
        }
    }

    pub async fn restart(&mut self) -> anyhow::Result<()> {
        self.close().await;
        self.launch().await
    }

    fn page(&self) -> anyhow::Result<&Page> {
        self.page
            .as_ref()
            .ok_or_else(|| anyhow!("Browser not launched"))
    }

    pub async fn goto(&self, url: &str) -> NavResult {
        let start = Instant::now();
        let timeout = Duration::from_millis(self.timeout_ms.max(1));
        let page = match self.page() {
            Ok(p) => p,
            Err(exc) => {
                return NavResult {
                    url: url.to_string(),
                    error: Some(format!("failed: {exc}")),
                    latency_ms: start.elapsed().as_millis() as i64,
                    ..NavResult::default()
                };
            }
        };

        let nav = tokio::time::timeout(timeout, page.goto(url)).await;
        match nav {
            Err(_) => NavResult {
                url: url.to_string(),
                title: String::new(),
                status: 0,
                error: Some("Navigation timeout".into()),
                latency_ms: start.elapsed().as_millis() as i64,
            },
            Ok(Err(exc)) => {
                let msg = exc.to_string();
                NavResult {
                    url: url.to_string(),
                    title: String::new(),
                    status: 0,
                    error: Some(normalize_nav_error(&msg)),
                    latency_ms: start.elapsed().as_millis() as i64,
                }
            }
            Ok(Ok(_)) => {
                let current = page
                    .url()
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| url.to_string());
                let title = page
                    .get_title()
                    .await
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let status = navigation_status(page).await;
                NavResult {
                    url: current,
                    title,
                    status,
                    error: None,
                    latency_ms: start.elapsed().as_millis() as i64,
                }
            }
        }
    }

    pub async fn scroll_random(&self) {
        let distance = rand::random_range(200..=800);
        if let Ok(page) = self.page() {
            let _ = page
                .evaluate(format!("window.scrollBy(0, {distance})"))
                .await;
            tokio::time::sleep(Duration::from_secs_f64(rand_float_range(0.3, 1.0))).await;
        }
    }

    pub async fn get_links(&self) -> Vec<PageLink> {
        let Ok(page) = self.page() else {
            return Vec::new();
        };
        let script = r#"() => {
            const anchors = document.querySelectorAll('a[href]');
            const result = [];
            for (const a of anchors) {
                const href = a.href;
                const text = (a.innerText || '').trim().substring(0, 120);
                if (href && href.startsWith('http') && text.length > 0) {
                    result.push({href, text});
                }
            }
            return result;
        }"#;
        match page.evaluate(script).await {
            Ok(value) => value.into_value::<Vec<PageLinkDto>>().unwrap_or_default()
                .into_iter()
                .map(|l| PageLink {
                    href: l.href,
                    text: l.text,
                })
                .collect(),
            Err(_) => Vec::new(),
        }
    }

    pub async fn click_link(&self, href: &str) -> NavResult {
        self.goto(href).await
    }

    pub async fn go_back(&self) {
        // Kept for parity with the Python BrowserManager API.
        let _ = self.page();
    }

    pub async fn open_new_tab(&mut self, url: &str) -> NavResult {
        let Some(browser) = self.browser.as_ref() else {
            return NavResult {
                url: url.to_string(),
                error: Some("failed: Browser not launched".into()),
                ..NavResult::default()
            };
        };
        match browser.new_page("about:blank").await {
            Ok(page) => {
                let _ = page.set_user_agent(USER_AGENT).await;
                self.page = Some(page);
                self.goto(url).await
            }
            Err(exc) => NavResult {
                url: url.to_string(),
                error: Some(format!("failed: {exc}")),
                ..NavResult::default()
            },
        }
    }

    pub async fn close_extra_tabs(&mut self) {
        let Some(browser) = self.browser.as_ref() else {
            return;
        };
        if let Ok(pages) = browser.pages().await {
            if pages.len() > 1 {
                for page in pages.into_iter().skip(1) {
                    let _ = page.close().await;
                }
            }
            if let Ok(remaining) = browser.pages().await {
                if let Some(first) = remaining.into_iter().next() {
                    self.page = Some(first);
                }
            }
        }
    }

    pub async fn search_google(&self, query: &str) -> NavResult {
        let encoded = query.replace(' ', "+");
        self.goto(&format!("https://www.google.com/search?q={encoded}"))
            .await
    }

    pub async fn search_bing(&self, query: &str) -> NavResult {
        let encoded = query.replace(' ', "+");
        self.goto(&format!("https://www.bing.com/search?q={encoded}"))
            .await
    }

    pub async fn screenshot(&self, path: &str) {
        if let Ok(page) = self.page() {
            let params = ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .full_page(false)
                .build();
            let _ = page.save_screenshot(params, Path::new(path)).await;
        }
    }

    pub async fn page_text_sample(&self, max_chars: usize) -> String {
        let Ok(page) = self.page() else {
            return String::new();
        };
        match page
            .evaluate("() => document.body?.innerText?.substring(0, 3000) || ''")
            .await
        {
            Ok(value) => {
                let text = value.into_value::<String>().unwrap_or_default();
                text.chars().take(max_chars).collect()
            }
            Err(_) => String::new(),
        }
    }

    pub async fn has_selector(&self, selector: &str) -> bool {
        let Ok(page) = self.page() else {
            return false;
        };
        page.find_element(selector).await.is_ok()
    }
}

#[derive(Debug, serde::Deserialize)]
struct PageLinkDto {
    href: String,
    text: String,
}

fn spawn_handler(mut handler: Handler) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(event) = handler.next().await {
            if event.is_err() {
                break;
            }
        }
    })
}

fn chrome_executable() -> Option<std::path::PathBuf> {
    for key in ["CHROME", "GOOGLE_CHROME_BIN", "CHROMIUM_PATH"] {
        if let Ok(value) = std::env::var(key) {
            let path = std::path::PathBuf::from(value);
            if path.exists() {
                return Some(path);
            }
        }
    }
    None
}

fn normalize_nav_error(msg: &str) -> String {
    let lower = msg.to_lowercase();
    if lower.contains("timeout") {
        return format!("Navigation timeout: {msg}");
    }
    if lower.contains("err_name_not_resolved") || lower.contains("name not resolved") {
        return format!("net::ERR_NAME_NOT_RESOLVED {msg}");
    }
    if lower.contains("net::err") {
        return msg.to_string();
    }
    format!("failed: {msg}")
}

async fn navigation_status(page: &Page) -> i64 {
    match page
        .evaluate("() => { const nav = performance.getEntriesByType('navigation')[0]; return nav && nav.responseStatus ? nav.responseStatus : 0; }")
        .await
    {
        Ok(value) => value.into_value::<i64>().unwrap_or(0),
        Err(_) => 0,
    }
}
