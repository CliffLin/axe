//! Owner-facing runtime text, for `axe runtimes list` and the Telegram
//! `/runtimes` command and runtime cards: the list of runtimes and the card
//! for an [`Alert`](crate::runtime::Alert). `runtime.rs` keeps the registry,
//! health and the JSON both functions read; the words live here.
use serde_json::Value;

use crate::runtime::{
    ADD_LOGIN_WAIT, ADD_REMOVED, DEGRADED, LIMITED, LOGIN_FAILED, LOGIN_OK, NEEDS_LOGIN, OK,
    PROBE_EVERY, REMOVED,
};

fn when(t: &Value) -> String {
    t.as_i64().map_or("-".into(), crate::bot::ts)
}

/// A runtime state for people: `needs login`, `failing`.
fn state_label(state: &str) -> &str {
    match state {
        NEEDS_LOGIN => "needs login",
        DEGRADED => "failing",
        s => s,
    }
}

/// One short line per runtime of a [`view`](crate::runtime::view), for `axe runtimes list` and
/// `/runtimes`: name, harness, state (with its last failure when not ok),
/// plan, live runs and quota when known.
pub fn render(v: &Value) -> String {
    let list = v["runtimes"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        return match v["report_age_seconds"].as_u64() {
            None => "runtimes: unknown (no node has reported since the server started)".into(),
            Some(_) => "runtimes: none reported".into(),
        };
    }
    let mut out = Vec::new();
    for r in &list {
        let state = r["state"].as_str().unwrap_or("?");
        let label = match r["never_logged_in"] == true {
            true => "not logged in",
            false => state_label(state),
        };
        let mut line = format!(
            "{} ({}): {}",
            r["name"].as_str().unwrap_or("?"),
            r["harness"].as_str().unwrap_or("?"),
            label
        );
        if !r["until"].is_null() {
            line.push_str(&format!(" until {}", when(&r["until"])));
        }
        let f = &r["last_failure"];
        if let (false, Some(c)) = (state == OK, f["class"].as_str()) {
            line.push_str(&format!(" (last failure {} at {})", c, when(&f["at"])));
        }
        if let Some(p) = r["plan"].as_str() {
            line.push_str(&format!(", plan {p}"));
        }
        line.push_str(&format!(", {} live", r["in_use"].as_u64().unwrap_or(0)));
        let q = &r["quota"];
        if let Some(u) = q["utilization"].as_f64() {
            line.push_str(&format!(
                ", quota {}% of {} (resets {})",
                (u * 100.0).round(),
                q["window"].as_str().unwrap_or("window"),
                when(&q["resets_at"])
            ));
        }
        let uses: Vec<&str> = r["uses"]
            .as_array()
            .map(|u| u.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !uses.is_empty() {
            line.push_str(&format!("; {}", uses.join("; ")));
        }
        out.push(line);
    }
    if v["stale"] == true {
        out.push(format!(
            "(stale: the node last reported {}s ago)",
            v["report_age_seconds"].as_u64().unwrap_or(0)
        ));
    }
    if let Some(fp) = v["key"]["fingerprint"].as_str() {
        out.push(format!(
            "dispatcher key {fp} (sealed forms show it; compare once)"
        ));
    }
    out.join("\n")
}

/// The owner card for an [`Alert`](crate::runtime::Alert) (its JSON form).
pub fn alert_text(a: &Value) -> String {
    let name = a["runtime"].as_str().unwrap_or("?");
    let harness = a["harness"].as_str().unwrap_or("?");
    let message = a["message"].as_str().unwrap_or("");
    let head = match (a["class"].as_str(), a["state"].as_str()) {
        (Some(LOGIN_OK), _) => {
            return format!("Runtime {name} ({harness}): the new login works; the runtime is ok.")
        }
        (Some(LOGIN_FAILED), Some(REMOVED)) => format!(
            "Runtime {name} ({harness}): its first login failed its check, so the runtime \
             /runtimes added was removed again. Add it again to retry."
        ),
        (Some(ADD_REMOVED), _) => format!(
            "Runtime {name} ({harness}) was removed again: it got no login within {} minutes \
             of /runtimes Add. Add it again to log in.",
            ADD_LOGIN_WAIT / 60
        ),
        (Some(LOGIN_FAILED), Some(NEEDS_LOGIN)) => format!(
            "Runtime {name} ({harness}): the new login failed its check, so the runtime still \
             needs a login. Log in again from /runtimes; it is also rechecked every {} minutes.",
            PROBE_EVERY.as_secs() / 60
        ),
        (Some(LOGIN_FAILED), s) => format!(
            "Runtime {name} ({harness}): the new login failed its check; the runtime stays {} \
             until a run says otherwise. Log in again from /runtimes if runs fail.",
            s.unwrap_or("?")
        ),
        (_, Some(NEEDS_LOGIN)) => format!(
            "Runtime {name} ({harness}) needs a new login. Its runs go to other healthy \
             runtimes meanwhile; it is probed every {} minutes and is ok again once the \
             login works.",
            PROBE_EVERY.as_secs() / 60
        ),
        (_, Some(LIMITED)) => format!(
            "Runtime {name} ({harness}) hit its usage limit until {}. Its runs go to other \
             healthy runtimes or wait for the reset.",
            when(&a["until"])
        ),
        (_, s) => format!("Runtime {name} ({harness}) is {}.", s.unwrap_or("?")),
    };
    match (message.is_empty(), a["class"].as_str()) {
        (true, _) => head,
        (false, Some(LOGIN_FAILED)) => format!("{head}\n\nThe check said: {message}"),
        (false, class) => format!("{head}\n\n{} {message}", class.unwrap_or("")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_list_is_one_line_per_runtime_with_failures_only_when_not_ok() {
        let v = json!({"runtimes": [
            {"name":"claude-1","harness":"claude-code","state":"ok","in_use":1,
             "last_failure":{"class":"auth_invalid","at":1800000000},
             "quota":{"utilization":0.67,"window":"seven_day","resets_at":1800000000}},
            {"name":"claude-2","harness":"claude-code","state":"needs_login","in_use":0,
             "last_failure":null},
            {"name":"codex-1","harness":"codex","state":"degraded","in_use":0,"until":1800000000,
             "last_failure":{"class":"provider_unavailable","at":1800000000}}],
            "report_age_seconds": 1, "stale": false});
        assert_eq!(
            render(&v),
            "claude-1 (claude-code): ok, 1 live, quota 67% of seven_day (resets 2027-01-15T08:00:00Z)\n\
             claude-2 (claude-code): needs login, 0 live\n\
             codex-1 (codex): failing until 2027-01-15T08:00:00Z (last failure \
             provider_unavailable at 2027-01-15T08:00:00Z), 0 live"
        );
        // Never logged in: said so.
        let v = json!({"runtimes": [{"name":"codex-2","harness":"codex","state":"needs_login",
            "never_logged_in":true,"in_use":0}], "report_age_seconds": 1});
        assert_eq!(render(&v), "codex-2 (codex): not logged in, 0 live");
    }

    /// The card for each alert `runtime.rs` raises (`Alert::to_json`).
    #[test]
    fn each_alert_has_its_owner_card() {
        let card = |class: &str, state: &str, message: &str| {
            alert_text(
                &json!({"runtime":"claude-1","harness":"claude-code","state":state,
                "class":class,"message":message,"until":null}),
            )
        };
        let text = card(LOGIN_FAILED, NEEDS_LOGIN, "Invalid token <redacted>");
        assert!(text.contains("the new login failed its check"), "{text}");
        assert!(
            text.ends_with("The check said: Invalid token <redacted>"),
            "{text}"
        );
        assert_eq!(
            card(LOGIN_OK, OK, ""),
            "Runtime claude-1 (claude-code): the new login works; the runtime is ok."
        );
        assert!(card(LOGIN_FAILED, OK, "bad").contains("stays ok"));
        let text = card(LOGIN_FAILED, REMOVED, "Not logged in");
        assert!(text.contains("was removed again. Add it again"), "{text}");
        let text = card(ADD_REMOVED, REMOVED, "");
        assert!(text.contains("got no login within 70 minutes"), "{text}");
    }
}
