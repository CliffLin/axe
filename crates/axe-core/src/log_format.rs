//! How a harness's CLI logs a run: one parser per harness row
//! ([`crate::harness::Harness::log`]) for a run's usage ([`crate::usage`]),
//! failure class ([`crate::failure`]), activity ([`crate::activity`]) and
//! the session transcripts retention prunes ([`crate::retention`]).
//!
//! A run whose agent drives no known harness (a custom `[agents.*]` command)
//! has its format read from the log itself ([`LogFormat::detect`]).
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// `claude -p --output-format stream-json`; transcripts
    /// `<login>/projects/<cwd>/<session>.jsonl`.
    Claude,
    /// `codex exec --json`; transcripts
    /// `<login>/sessions/YYYY/MM/DD/rollout-<time>-<session>.jsonl`, which
    /// also name a run's model.
    Codex,
    /// `opencode run --format json` (OpenCode 2.x): `step_start`, `text`,
    /// `tool_use`, `step_finish` (tokens and cost of one model call),
    /// `retry` and `error` lines, each with the `sessionID`. Sessions live
    /// in the CLI's own database (`<data>/opencode/opencode.db`), not in
    /// transcript files.
    OpenCode,
}

/// Top-level event types only one format writes.
const CLAUDE_EVENTS: &[&str] = &[
    "system",
    "assistant",
    "user",
    "result",
    "rate_limit_event",
    "stream_event",
];
const CODEX_EVENTS: &[&str] = &[
    "thread.started",
    "turn.started",
    "turn.completed",
    "turn.failed",
    "item.started",
    "item.updated",
    "item.completed",
];
const OPENCODE_EVENTS: &[&str] = &["step_start", "step_finish", "tool_use", "retry"];

impl LogFormat {
    /// The format of harness `harness`'s logs, else of the log at `path`.
    pub fn of(harness: &str, path: &Path) -> LogFormat {
        crate::harness::get(harness).map_or_else(|| LogFormat::detect(path), |h| h.log)
    }

    /// The format of the log at `path`, from its first event only one format
    /// writes. A log with none is Claude's, unless it holds a top-level
    /// `error` event (Codex's, e.g. a failure before the thread started).
    pub fn detect(path: &Path) -> LogFormat {
        let Ok(file) = File::open(path) else {
            return LogFormat::Claude;
        };
        let mut error = false;
        for line in BufReader::new(file).split(b'\n') {
            let Ok(line) = line else { break };
            let text = String::from_utf8_lossy(&line);
            if !text.contains("\"type\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(text.trim()) else {
                continue;
            };
            match v["type"].as_str() {
                Some(t) if CODEX_EVENTS.contains(&t) => return LogFormat::Codex,
                Some(t) if CLAUDE_EVENTS.contains(&t) => return LogFormat::Claude,
                Some(t) if OPENCODE_EVENTS.contains(&t) => return LogFormat::OpenCode,
                Some("error") => error = true,
                _ => {}
            }
        }
        if error {
            LogFormat::Codex
        } else {
            LogFormat::Claude
        }
    }

    /// The run's token usage and cost. `transcript_logins` are the login
    /// directories whose transcripts may name the run's model
    /// ([`LogFormat::model_in_transcript`]).
    pub fn usage(self, path: &Path, transcript_logins: &[PathBuf]) -> crate::usage::Parsed {
        match self {
            LogFormat::Claude => crate::usage::parse_claude(path),
            LogFormat::Codex => crate::usage::parse_codex(path, transcript_logins),
            LogFormat::OpenCode => crate::usage::parse_opencode(path),
        }
    }

    /// The failure that ended the run, if not the task's own.
    pub fn failure(self, path: &Path) -> Option<crate::failure::Failure> {
        match self {
            LogFormat::Claude => crate::failure::claude(path),
            LogFormat::Codex => crate::failure::codex(path),
            LogFormat::OpenCode => crate::failure::opencode(path),
        }
    }

    /// The activity of one log line, if it is an item this format reports.
    pub fn activity(self, v: &Value) -> Option<String> {
        match self {
            LogFormat::Claude => crate::activity::claude(v),
            LogFormat::Codex => crate::activity::codex(v),
            LogFormat::OpenCode => crate::activity::opencode(v),
        }
    }

    /// The session transcripts under login directory `dir`.
    pub fn sessions(self, dir: &Path) -> Vec<crate::retention::Item> {
        match self {
            LogFormat::Claude => crate::retention::scan_claude(dir),
            LogFormat::Codex => crate::retention::scan_codex(dir),
            // In the CLI's database: nothing for retention to prune as files.
            LogFormat::OpenCode => vec![],
        }
    }

    /// The log does not name the run's model; the login's transcript does.
    pub fn model_in_transcript(self) -> bool {
        self == LogFormat::Codex
    }
}
