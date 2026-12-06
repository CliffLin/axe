//! Why an agent run failed, read from its log by its harness's parser
//! (`log_format::LogFormat::failure`): Claude Code stream-json
//! (`claude -p --output-format stream-json`, [`claude`]), Codex JSONL
//! (`codex exec --json`, [`codex`]), OpenCode JSON lines
//! (`opencode run --format json`, [`opencode`]), Pi JSON lines
//! (`pi --mode json`, [`pi`]) or Antigravity stream-json
//! (`agy -p --output-format stream-json`, [`antigravity`]).
//!
//! Four classes are not the task's fault, so the node retries them later
//! instead of escalating: an exhausted usage quota, an exhausted prepaid
//! balance, an invalid login and an unavailable provider. Only the run's
//! final outcome counts (a retried error the CLI recovered from is not a
//! failure), and anything unrecognized is a task error (`None`), handled as
//! before.
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use serde_json::{json, Value};

/// Upper bound of the retry backoff after a model-API failure (`failure.rs`).
pub const API_BACKOFF_CAP_SECONDS: i64 = 1800;

/// Retry delay after `streak` consecutive model-API failure runs (1-based):
/// 60 s, doubling, capped at [`API_BACKOFF_CAP_SECONDS`].
pub fn api_backoff_seconds(streak: i64) -> i64 {
    let shift = streak.clamp(1, 16) - 1;
    (60_i64 << shift).min(API_BACKOFF_CAP_SECONDS)
}

pub const QUOTA_EXHAUSTED: &str = "quota_exhausted";
pub const AUTH_INVALID: &str = "auth_invalid";
pub const PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
/// The provider refused for lack of prepaid credit (HTTP 402). The runtime
/// keeps its health state (`runtime::Registry::mark`); the run is retried
/// after the API backoff.
pub const OUT_OF_CREDIT: &str = "out_of_credit";

/// Longest message kept, class prefix included.
const MAX_MESSAGE: usize = 200;

#[derive(Debug, Clone, PartialEq)]
pub struct Failure {
    pub class: &'static str,
    /// HTTP status, when the CLI reported one.
    pub status: Option<i64>,
    pub message: String,
    /// Unix seconds when the quota resets, when the CLI reported it.
    pub retry_at: Option<i64>,
}

impl Failure {
    /// The `api_error` object sent with a run's end. `message` starts with the
    /// class, so every note that quotes it names the class.
    pub fn to_json(&self) -> Value {
        let message: String = format!("{}: {}", self.class, self.message)
            .chars()
            .take(MAX_MESSAGE)
            .collect();
        json!({"class": self.class, "status": self.status, "message": message,
               "retry_at": self.retry_at})
    }

    /// `"<status> <class>: <message>"` for a note, without a missing status.
    pub fn note(&self) -> String {
        note(&self.to_json())
    }
}

/// [`Failure::note`] for a received `api_error` object.
pub fn note(api_error: &Value) -> String {
    let message = api_error["message"].as_str().unwrap_or("");
    match api_error["status"].as_i64() {
        Some(status) => format!("{status} {message}"),
        None => message.to_string(),
    }
}

/// HTTP statuses that mean "the API is unavailable right now", not "this request
/// is wrong": an edge block (403), timeout, rate limit and server errors
/// (including 529 overloaded).
fn transient_status(status: i64) -> bool {
    matches!(status, 403 | 408 | 429 | 500..=599)
}

/// Claude Code's typed `api_error` kinds on a failed `result`, by class.
const CLAUDE_QUOTA: &[&str] = &["usage_limit_reached"];
const CLAUDE_AUTH: &[&str] = &[
    "stored_login_refused",
    "gateway_signin_required",
    "gateway_session_expired",
];
/// Claude Code's typed `error` on the `assistant` message an API error ended the
/// turn with (the Agent SDK's `SDKAssistantMessageError`). A runtime that was
/// never logged in reports only this: its `result` says "Not logged in" with no
/// `api_error` kind or status.
const CLAUDE_AUTH_MESSAGE: &str = "authentication_failed";
const CLAUDE_OUTAGE: &[&str] = &[
    "connection_failed",
    "stream_idle_timeout",
    "network_edge_blocked",
];

/// Calls `on` with each line of the log at `path`, and its JSON when the
/// line holds one of `needles` or `also` accepts it (the rest skip the
/// parse). `None` when the log cannot be opened.
fn scan(
    path: &Path,
    needles: &[&str],
    also: impl Fn(&str) -> bool,
    mut on: impl FnMut(&str, Option<Value>),
) -> Option<()> {
    let reader = BufReader::new(File::open(path).ok()?);
    for line in reader.split(b'\n') {
        let Ok(line) = line else { break };
        let text = String::from_utf8_lossy(&line);
        // Cheap filter: only top-level event types we read; JSON nested in tool
        // output is escaped and never matches.
        if !needles.iter().any(|k| text.contains(k)) && !also(&text) {
            on(&text, None);
            continue;
        }
        on(&text, serde_json::from_str::<Value>(text.trim()).ok());
    }
    Some(())
}

/// Claude Code stream-json: the failure that ended the run logged at `path`.
pub fn claude(path: &Path) -> Option<Failure> {
    let mut result = None;
    // The typed error of the latest assistant message since the last result.
    let mut message_error = None;
    let mut result_message_error = None;
    let mut rate_limit = None;
    // An assistant message is parsed only for its typed `error`.
    let typed_error =
        |text: &str| text.contains("\"type\":\"assistant\"") && text.contains("\"error\":\"");
    scan(
        path,
        &["\"type\":\"result\"", "\"type\":\"rate_limit_event\""],
        typed_error,
        |text, v| {
            // One without a typed error clears an earlier one (that turn went on).
            if text.contains("\"type\":\"assistant\"") && !typed_error(text) {
                message_error = None;
            }
            let Some(v) = v else { return };
            match v["type"].as_str() {
                Some("result") => {
                    result = Some(v);
                    result_message_error = message_error.take();
                }
                Some("assistant") => message_error = v["error"].as_str().map(String::from),
                Some("rate_limit_event") => rate_limit = Some(v["rate_limit_info"].clone()),
                _ => {}
            }
        },
    )?;
    claude_result(
        &result?,
        result_message_error.as_deref(),
        rate_limit.as_ref(),
    )
}

/// Claude Code: the last `result` must be an error. A quota shows as the typed
/// `usage_limit_reached` or a latest `rate_limit_event` with status `rejected`
/// (its `resetsAt` is the retry time); an exhausted prepaid balance as an API
/// error with status 402 (an Anthropic-shaped provider's "insufficient
/// balance"); an expired login as 401 or a typed login kind (or an API error
/// after an `authentication_failed` assistant message, e.g. "Not logged
/// in"); an outage as a transient status or a typed network kind.
fn claude_result(
    r: &Value,
    message_error: Option<&str>,
    rate_limit: Option<&Value>,
) -> Option<Failure> {
    if r["is_error"] != true {
        return None;
    }
    let status = r["api_error_status"].as_i64();
    let kind = r["api_error"].as_str().unwrap_or("");
    let api_error = r["terminal_reason"] == "api_error";
    let rejected = rate_limit.filter(|l| l["status"] == "rejected");
    let class = if CLAUDE_QUOTA.contains(&kind) || rejected.is_some() {
        QUOTA_EXHAUSTED
    } else if api_error && status == Some(402) {
        OUT_OF_CREDIT
    } else if CLAUDE_AUTH.contains(&kind)
        || (api_error && (status == Some(401) || message_error == Some(CLAUDE_AUTH_MESSAGE)))
    {
        AUTH_INVALID
    } else if CLAUDE_OUTAGE.contains(&kind) || (api_error && status.is_some_and(transient_status)) {
        PROVIDER_UNAVAILABLE
    } else {
        return None;
    };
    let retry_at = (class == QUOTA_EXHAUSTED)
        .then(|| rate_limit?["resetsAt"].as_i64())
        .flatten()
        // Seconds in the stream; accept milliseconds too.
        .map(|t| if t > 100_000_000_000 { t / 1000 } else { t });
    Some(Failure {
        class,
        status,
        message: r["result"].as_str().unwrap_or("").to_string(),
        retry_at,
    })
}

/// Codex JSONL: the message of the last `turn.failed` or `error` event not
/// followed by a new or completed turn, in the run logged at `path`.
pub fn codex(path: &Path) -> Option<Failure> {
    let mut error = None;
    scan(
        path,
        &["\"type\":\"turn.", "\"type\":\"error\""],
        |_| false,
        |_, v| {
            let Some(v) = v else { return };
            match v["type"].as_str() {
                Some("turn.started" | "turn.completed") => error = None,
                Some("turn.failed") => error = v["error"]["message"].as_str().map(String::from),
                Some("error") => error = v["message"].as_str().map(String::from),
                _ => {}
            }
        },
    )?;
    codex_message(&error?)
}

/// OpenCode `run --format json`: the `error` event that ended the run (it
/// retries rate limits and server errors itself, as `retry` events, and
/// writes `error` only when it gives up). Its typed error
/// (`provider.auth`, `provider.quota`, `provider.rate-limit`) and HTTP
/// status, as seen from OpenCode 2.4.3 against a provider answering 401,
/// 402 and 429 (`tests/fixtures/opencode/`).
pub fn opencode(path: &Path) -> Option<Failure> {
    let mut error = None;
    scan(
        path,
        &["\"type\":\"error\"", "\"type\":\"step_finish\""],
        |_| false,
        |_, v| {
            let Some(v) = v else { return };
            match v["type"].as_str() {
                Some("step_finish") => error = None,
                Some("error") => error = Some(v["error"].clone()),
                _ => {}
            }
        },
    )?;
    let e = error?;
    let status = e["status"].as_i64();
    let kind = e["type"].as_str().unwrap_or("");
    let class = match (kind, status) {
        (_, Some(402)) | ("provider.quota", _) => OUT_OF_CREDIT,
        (_, Some(401)) | ("provider.auth", _) => AUTH_INVALID,
        (_, Some(s)) if transient_status(s) => PROVIDER_UNAVAILABLE,
        ("provider.rate-limit" | "provider.unavailable", _) => PROVIDER_UNAVAILABLE,
        _ => return None,
    };
    Some(Failure {
        class,
        status,
        message: e["message"].as_str().unwrap_or(kind).to_string(),
        retry_at: None,
    })
}

/// Pi `--mode json`: the failed model call that ended the run, the last
/// assistant `message_end` with `stopReason: "error"` (Pi retries rate
/// limits and server errors itself, `auto_retry_start`, and a later call
/// that worked clears it). Its `errorMessage` starts with the HTTP status
/// (`401: {...}` from OpenAI-shaped providers, `401 {...}` from
/// Anthropic-shaped ones), as seen from Pi 1.7.0 against a provider
/// answering 401, 402 and 429 (`tests/fixtures/pi/`). Pi exits 0 either way
/// (`LogFormat::exit_failure`).
pub fn pi(path: &Path) -> Option<Failure> {
    let mut error: Option<String> = None;
    scan(
        path,
        &["\"type\":\"message_end\""],
        |_| false,
        |_, v| {
            let Some(v) = v else { return };
            let m = &v["message"];
            if v["type"] != "message_end" || m["role"] != "assistant" {
                return;
            }
            error = match m["stopReason"].as_str() {
                Some("error") => Some(m["errorMessage"].as_str().unwrap_or("").to_string()),
                _ => None,
            };
        },
    )?;
    let message = error?;
    let digits: String = message.chars().take_while(char::is_ascii_digit).collect();
    let status = (digits.len() == 3 && message[3..].starts_with([':', ' ']))
        .then(|| digits.parse::<i64>().ok())
        .flatten();
    let class = match status? {
        402 => OUT_OF_CREDIT,
        401 => AUTH_INVALID,
        s if transient_status(s) => PROVIDER_UNAVAILABLE,
        _ => return None,
    };
    Some(Failure {
        class,
        status,
        message,
        retry_at: None,
    })
}

/// Antigravity `agy -p --output-format stream-json`: the failure of the
/// run's `result` (`status: "ERROR"`). A failed model call also writes
/// `AGY_ERROR: {json}` to stderr, with the HTTP `error_code` and the API's
/// `status` (`UNAUTHENTICATED`, `RESOURCE_EXHAUSTED`); the CLI retries a
/// `retryable` one itself (about two minutes for a 429) before it writes
/// it. A run that is not signed in waits 60 s for a sign-in nobody gives,
/// then fails "authentication failed or timed out". As seen from 1.5.22
/// against a Gemini API mock answering 401, 429 and 503, and signed out
/// (`tests/fixtures/antigravity/`).
pub fn antigravity(path: &Path) -> Option<Failure> {
    let mut agy_error: Option<Value> = None;
    let mut result: Option<Value> = None;
    scan(
        path,
        &["\"event\":\"result\""],
        |t| t.starts_with("AGY_ERROR: "),
        |text, v| {
            if let Some(json) = text.trim().strip_prefix("AGY_ERROR: ") {
                agy_error = serde_json::from_str(json).ok();
                return;
            }
            let Some(v) = v else { return };
            if v["event"] == "result" {
                result = Some(v["result"].clone());
            }
        },
    )?;
    let r = result?;
    if r["status"] != "ERROR" {
        return None;
    }
    let message = r["error"].as_str().unwrap_or("").to_string();
    let lower = message.to_lowercase();
    if lower.starts_with("authentication failed") || lower.contains("authentication required") {
        return Some(Failure {
            class: AUTH_INVALID,
            status: None,
            message,
            retry_at: None,
        });
    }
    let e = agy_error?;
    let status = e["error_code"].as_i64();
    let class = match (e["status"].as_str().unwrap_or(""), status) {
        ("UNAUTHENTICATED", _) | (_, Some(401)) => AUTH_INVALID,
        (_, Some(s)) if transient_status(s) => PROVIDER_UNAVAILABLE,
        _ => return None,
    };
    Some(Failure {
        class,
        status,
        message,
        retry_at: None,
    })
}

/// The first line of the error a failed run's CLI reported, whatever its
/// cause (the owner's words for why a run failed): the error of an
/// Antigravity `result` with status `ERROR`, the text of a Claude Code
/// `result` with `is_error`, the message of Codex's last `turn.failed` or
/// `error` event. `None` for other formats or when the log names none.
pub fn error_line(format: crate::log_format::LogFormat, path: &Path) -> Option<String> {
    use crate::log_format::LogFormat;
    let needles: &[&str] = match format {
        LogFormat::Antigravity => &["\"event\":\"result\""],
        LogFormat::Claude => &["\"type\":\"result\""],
        LogFormat::Codex => &["\"type\":\"turn.", "\"type\":\"error\""],
        LogFormat::OpenCode | LogFormat::Pi => return None,
    };
    // The latest event that ends a run (or, for Codex, a turn) sets it:
    // its error, or none when it succeeded.
    let mut error: Option<String> = None;
    let text = |v: &Value| v.as_str().map(String::from);
    scan(
        path,
        needles,
        |_| false,
        |_, v| {
            let Some(v) = v else { return };
            match (format, v["type"].as_str()) {
                (LogFormat::Antigravity, _) if v["event"] == "result" => {
                    let r = &v["result"];
                    error = (r["status"] == "ERROR")
                        .then(|| text(&r["error"]))
                        .flatten();
                }
                (LogFormat::Claude, Some("result")) => {
                    error = (v["is_error"] == true)
                        .then(|| text(&v["result"]).or(text(&v["errors"][0])))
                        .flatten();
                }
                (LogFormat::Codex, Some("turn.started" | "turn.completed")) => error = None,
                (LogFormat::Codex, Some("turn.failed")) => error = text(&v["error"]["message"]),
                (LogFormat::Codex, Some("error")) => error = text(&v["message"]),
                _ => {}
            }
        },
    )?;
    let line = error?
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())?
        .to_string();
    Some(line.chars().take(MAX_MESSAGE).collect())
}

/// Codex reports failures as text only; the phrases are its `CodexErr`
/// messages (openai/codex `codex-rs/protocol/src/error.rs`).
fn codex_message(message: &str) -> Option<Failure> {
    let m = message.to_lowercase().replace('\u{2019}', "'");
    let has = |needles: &[&str]| needles.iter().any(|n| m.contains(n));
    let class = if has(&[
        "hit your usage limit",
        "quota exceeded",
        "workspace is out of credits",
        "hit your spend cap",
    ]) {
        QUOTA_EXHAUSTED
    } else if has(&[
        "access token could not be refreshed",
        "unexpected status 401",
    ]) {
        AUTH_INVALID
    } else if has(&[
        "model is at capacity",
        "experiencing high demand",
        "exceeded retry limit, last status: 429",
        "exceeded retry limit, last status: 5",
        "unexpected status 5",
    ]) {
        PROVIDER_UNAVAILABLE
    } else {
        return None;
    };
    Some(Failure {
        class,
        status: None,
        message: message.to_string(),
        retry_at: None,
    })
}
