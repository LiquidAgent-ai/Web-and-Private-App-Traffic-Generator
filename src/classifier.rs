//! Classify navigation results as allowed/blocked/warning/etc.

use crate::models::{NavResult, ResultType};

const BLOCK_STRINGS: &[&str] = &[
    "access denied",
    "this site is blocked",
    "zscaler",
    "security policy",
    "web policy violation",
    "your organization's policy",
    "the url you requested has been blocked",
    "internet security by zscaler",
    "blocked by your organization",
    "url filtering rule",
    "firewall rule",
];

const WARNING_STRINGS: &[&str] = &[
    "caution",
    "warning",
    "proceed with caution",
    "this connection is not private",
    "your connection is not private",
    "net::err_cert",
    "ssl_error",
    "security warning",
];

pub fn classify_result(nav: &NavResult, page_text: &str) -> ResultType {
    let error = nav.error.clone().unwrap_or_default().to_lowercase();
    let title = nav.title.to_lowercase();
    let text_lower = page_text.to_lowercase();

    if error.contains("timeout") || error.contains("navigation timeout") {
        return ResultType::Timeout;
    }
    if error.contains("net::err_name_not_resolved") {
        return ResultType::DnsFailure;
    }
    if !error.is_empty() && (error.contains("net::err") || error.contains("failed")) {
        return ResultType::LoadFailure;
    }

    let combined = format!("{title} {text_lower}");
    if BLOCK_STRINGS.iter().any(|sig| combined.contains(sig)) {
        return ResultType::Blocked;
    }
    if WARNING_STRINGS.iter().any(|sig| combined.contains(sig)) {
        return ResultType::Warning;
    }
    if nav.status >= 400 {
        return ResultType::Failed;
    }
    if matches!(nav.status, 301 | 302 | 303 | 307 | 308) {
        return ResultType::Redirected;
    }
    ResultType::Allowed
}

pub fn classify_private_app(
    nav: &NavResult,
    page_text: &str,
    expected_title: &str,
    _expected_selector_present: bool,
) -> ResultType {
    let base = classify_result(nav, page_text);
    if matches!(
        base,
        ResultType::Blocked
            | ResultType::Timeout
            | ResultType::DnsFailure
            | ResultType::LoadFailure
            | ResultType::Failed
    ) {
        return base;
    }
    let title = nav.title.to_lowercase();
    if !expected_title.is_empty() && !title.contains(&expected_title.to_lowercase()) {
        return ResultType::Warning;
    }
    base
}

pub fn should_screenshot(result_type: ResultType) -> bool {
    matches!(
        result_type,
        ResultType::Blocked
            | ResultType::Warning
            | ResultType::Failed
            | ResultType::Timeout
            | ResultType::DnsFailure
            | ResultType::LoadFailure
            | ResultType::DownloadBlocked
    )
}
