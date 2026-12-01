//! The model providers a runtime can hold an API key for, one row each:
//! who serves and bills the model (DeepSeek, OpenRouter), as distinct from
//! the tool that runs the session (`harness.rs`). A harness lists which
//! rows it takes ([`crate::harness::Providers`]); a row names the tools
//! that can use it ([`Provider::tools`]). Adding a provider is adding a
//! row, verified against the provider's own docs when it is added.

use std::time::Duration;

/// The model names Claude Code asks for per tier, when it talks to a
/// provider's Anthropic-Messages endpoint instead of Anthropic.
#[derive(Debug)]
pub struct ClaudeModels {
    pub opus: &'static str,
    pub sonnet: &'static str,
    pub haiku: &'static str,
    pub subagent: &'static str,
}

/// How a provider takes its key on the key check and the model list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth {
    /// `Authorization: Bearer <key>`.
    Bearer,
    /// The key in this header (`x-goog-api-key`).
    Header(&'static str),
}

/// The shape of a provider's model list ([`parse_models`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelList {
    /// OpenAI's: `{"data": [{"id", "created"?}]}` (OpenAI, DeepSeek,
    /// OpenRouter, Anthropic, and OpenAI-compatible servers).
    Data,
    /// Gemini's: `{"models": [{"name": "models/<id>",
    /// "supportedGenerationMethods"}]}`.
    Gemini,
}

/// The id of the custom row (`Other…`).
pub const OTHER: &str = "other";

/// The most models a model pick offers: the suggested one, then the
/// provider's list (newest first where it dates them).
pub const MODELS_MAX: usize = 48;

#[derive(Debug)]
pub struct Provider {
    /// The id rules, logins and forms use (`deepseek`).
    pub id: &'static str,
    /// For people (`DeepSeek`).
    pub label: &'static str,
    /// The variable the CLIs read the key from, and the name of the file
    /// the key is stored in (a runtime's `login/<env>`).
    pub env: &'static str,
    /// The key's format, for the sealed form and the login: prefix (may be
    /// empty when the provider documents none), min and max length.
    pub key: (&'static str, usize, usize),
    /// A request that costs nothing and needs the key: `GET` with the key
    /// as [`Provider::auth`] says; 200 means a working key, a status in
    /// [`Provider::bad_key`] a wrong one. The login check and the probe of
    /// a key login. Empty on a [`Provider::custom`] row: from its base URL.
    pub key_check: &'static str,
    /// How the key goes with the key check and the model list.
    pub auth: Auth,
    /// Other headers the provider's API requires on every call.
    pub headers: &'static [(&'static str, &'static str)],
    /// The statuses that mean a wrong key (401 and 403 for most; Gemini
    /// answers a wrong key with 400).
    pub bad_key: &'static [u16],
    /// The provider's model list (`GET`, the key as for the key check),
    /// for the model pick after a login; empty on a custom row.
    pub models: &'static str,
    /// The shape of that list.
    pub list: ModelList,
    /// Any OpenAI-compatible base URL the owner gives with the key
    /// (`Other…`): its key check and model list are `<base>/models`, or
    /// `<base>/v1/models` for Claude Code's Anthropic-compatible URL.
    pub custom: bool,
    /// The account's balance, when the provider has an endpoint for it.
    pub balance: Option<&'static str>,
    /// The model a runtime with this provider uses when a rule names none
    /// and the owner picked none ([`crate::runtime::Health::models`]); the
    /// suggested first pick. Empty on a custom row: its first listed model.
    pub default_model: &'static str,
    /// The harnesses ([`crate::harness::Harness::name`]) that can use it.
    pub tools: &'static [&'static str],
    /// The provider's Anthropic-Messages base URL, which Claude Code is
    /// pointed at (`ANTHROPIC_BASE_URL`); set when `tools` lists
    /// `claude-code`, except on a custom row (the owner's URL).
    pub anthropic_url: Option<&'static str>,
    /// What Claude Code asks for per tier on that endpoint.
    pub claude_models: Option<ClaudeModels>,
    /// Where people get a key.
    pub console: &'static str,
}

pub const PROVIDERS: &[Provider] = &[
    // https://api-docs.deepseek.com/api/list-models (GET /models, bearer),
    // https://api-docs.deepseek.com/quick_start/error_codes (401 wrong key,
    // 402 out of balance), https://api-docs.deepseek.com/api/get-user-balance,
    // Claude Code: https://api-docs.deepseek.com/quick_start/agent_integrations/claude_code/
    // DeepSeek documents no key prefix.
    Provider {
        id: "deepseek",
        label: "DeepSeek",
        env: "DEEPSEEK_API_KEY",
        key: ("", 20, 256),
        key_check: "https://api.deepseek.com/models",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        models: "https://api.deepseek.com/models",
        list: ModelList::Data,
        custom: false,
        balance: Some("https://api.deepseek.com/user/balance"),
        default_model: "deepseek-flash",
        tools: &["claude-code", "opencode", "pi"],
        anthropic_url: Some("https://api.deepseek.com/anthropic"),
        claude_models: Some(ClaudeModels {
            opus: "deepseek-flash[1m]",
            sonnet: "deepseek-flash[1m]",
            haiku: "deepseek-flash",
            subagent: "deepseek-flash",
        }),
        console: "platform.deepseek.com",
    },
    // Model list: https://api-docs.deepseek.com/api/list-models.
    // https://openrouter.ai/docs/api-reference/api-keys/get-current-key
    // (GET /api/v1/key, bearer; 401 on a wrong key; `/api/v1/models` is a
    // public catalog, so no key check), key format `sk-or-v1-` and 64 hex
    // (https://openrouter.ai/docs/api_reference/authentication), credits
    // need a management key (no balance here). Claude Code:
    // https://openrouter.ai/docs/guides/guides/claude-code-integration
    // Model list: https://openrouter.ai/docs/api-reference/models/get-models
    // (`supported_parameters` filter, `data[].created`; newest first).
    Provider {
        id: "openrouter",
        label: "OpenRouter",
        env: "OPENROUTER_API_KEY",
        key: ("sk-or-v1-", 73, 128),
        key_check: "https://openrouter.ai/api/v1/key",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        // Only models that take tools: a coding agent calls tools.
        models: "https://openrouter.ai/api/v1/models?supported_parameters=tools",
        list: ModelList::Data,
        custom: false,
        balance: None,
        default_model: "~anthropic/claude-sonnet-latest",
        tools: &["claude-code", "opencode", "pi"],
        anthropic_url: Some("https://openrouter.ai/api"),
        claude_models: Some(ClaudeModels {
            opus: "~anthropic/claude-opus-latest[1m]",
            sonnet: "~anthropic/claude-sonnet-latest[1m]",
            haiku: "~anthropic/claude-haiku-latest",
            subagent: "~anthropic/claude-opus-latest[1m]",
        }),
        console: "openrouter.ai/keys",
    },
    // https://developers.openai.com/api/reference/resources/models/methods/list
    // (GET /v1/models, bearer; `data[]` of `{id, object, created,
    // owned_by}`, no pagination); a wrong key is 401 `invalid_api_key`
    // (live, 20261201). OpenAI documents no key format: `sk-` as the Codex
    // row's API key check. Models:
    // https://developers.openai.com/api/docs/models. OpenCode (models.dev
    // `openai.env`) and Pi (`providers.md`) read `OPENAI_API_KEY`.
    Provider {
        id: "openai",
        label: "OpenAI",
        env: "OPENAI_API_KEY",
        key: ("sk-", 20, 512),
        key_check: "https://api.openai.com/v1/models",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        models: "https://api.openai.com/v1/models",
        list: ModelList::Data,
        custom: false,
        balance: None,
        default_model: "gpt-6.2-sol",
        tools: &["opencode", "pi"],
        anthropic_url: None,
        claude_models: None,
        console: "platform.openai.com/api-keys",
    },
    // https://platform.claude.com/docs/en/api/models-list (GET /v1/models,
    // `limit` 1 to 1000, newest first; `data[]` of `{id, display_name,
    // created_at, type}`) and https://platform.claude.com/docs/en/api/overview
    // (`Authorization: Bearer` takes a Developer API key; `anthropic-version`
    // required); a wrong key is 401 `authentication_error` (live,
    // 20261201). Key prefix `sk-ant-` as the Claude Code row's API key
    // check (Pi `providers.md`: `ANTHROPIC_API_KEY=sk-ant-...`). Models:
    // https://platform.claude.com/docs/en/about-claude/models/overview.
    // Claude Code takes an Anthropic key as its own API key login, so this
    // row is for OpenCode and Pi, which read `ANTHROPIC_API_KEY`.
    Provider {
        id: "anthropic",
        label: "Anthropic",
        env: "ANTHROPIC_API_KEY",
        key: ("sk-ant-", 40, 256),
        key_check: "https://api.anthropic.com/v1/models",
        auth: Auth::Bearer,
        headers: &[("anthropic-version", "2026-10-21")],
        bad_key: &[401, 403],
        models: "https://api.anthropic.com/v1/models?limit=1000",
        list: ModelList::Data,
        custom: false,
        balance: None,
        default_model: "claude-sonnet-5-5",
        tools: &["opencode", "pi"],
        anthropic_url: None,
        claude_models: None,
        console: "platform.claude.com/settings/keys",
    },
    // https://aistudio.google.com/api-reference/models/list-models (GET
    // /v1beta/models, `pageSize` up to 1000; `models[]` of `{name:
    // "models/<id>", supportedGenerationMethods}`, `nextPageToken`) and
    // https://aistudio.google.com/docs/api-key (`x-goog-api-key` header;
    // `GEMINI_API_KEY`). A wrong key is 400 `API_KEY_INVALID` (live,
    // 20261201), not 401. Google documents no key format. Models:
    // https://aistudio.google.com/docs/models. Pi reads `GEMINI_API_KEY`
    // (`providers.md`), and so does OpenCode (models.dev `google.env`).
    Provider {
        id: "google",
        label: "Google Gemini",
        env: "GEMINI_API_KEY",
        key: ("", 20, 256),
        key_check: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
        auth: Auth::Header("x-goog-api-key"),
        headers: &[],
        bad_key: &[400, 401, 403],
        models: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1000",
        list: ModelList::Gemini,
        custom: false,
        balance: None,
        default_model: "gemini-3.8-flash",
        tools: &["opencode", "pi"],
        anthropic_url: None,
        claude_models: None,
        console: "aistudio.google.com/apikey",
    },
    // Any OpenAI-compatible server (`Other…`): the owner gives its base URL
    // with the key. Its key check and model list are OpenAI's list models
    // call on that URL (`<base>/models`, bearer, `data[].id`); for Claude
    // Code an Anthropic-compatible base URL (`ANTHROPIC_BASE_URL`), checked
    // with Anthropic's (`<base>/v1/models`). Key format: any.
    Provider {
        id: OTHER,
        label: "Other",
        env: "OTHER_API_KEY",
        key: ("", 1, 4096),
        key_check: "",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        models: "",
        list: ModelList::Data,
        custom: true,
        balance: None,
        default_model: "",
        tools: &["claude-code", "opencode", "pi"],
        anthropic_url: None,
        claude_models: None,
        console: "",
    },
];

/// Every row: [`PROVIDERS`], plus test rows in this crate's tests.
fn rows() -> impl Iterator<Item = &'static Provider> {
    PROVIDERS.iter().chain(TEST_PROVIDERS)
}

#[cfg(not(test))]
const TEST_PROVIDERS: &[Provider] = &[];
/// Two rows for the test harness that takes the provider table
/// (`harness::TEST_HARNESSES`).
#[cfg(test)]
const TEST_PROVIDERS: &[Provider] = &[
    Provider {
        id: "acme",
        label: "Acme",
        env: "ACME_API_KEY",
        key: ("ak-", 10, 64),
        key_check: "https://api.acme.test/v1/models",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        models: "https://api.acme.test/v1/models",
        list: ModelList::Data,
        custom: false,
        balance: None,
        default_model: "acme-1",
        tools: &["keys-test"],
        anthropic_url: None,
        claude_models: None,
        console: "acme.test",
    },
    Provider {
        id: "acme2",
        label: "Acme Two",
        env: "ACME2_API_KEY",
        key: ("", 10, 64),
        key_check: "https://acme2.test/key",
        auth: Auth::Bearer,
        headers: &[],
        bad_key: &[401, 403],
        models: "https://acme2.test/models",
        list: ModelList::Data,
        custom: false,
        balance: None,
        default_model: "big",
        tools: &["keys-test"],
        anthropic_url: None,
        claude_models: None,
        console: "acme2.test",
    },
];

/// The provider `id`.
pub fn get(id: &str) -> Option<&'static Provider> {
    rows().find(|p| p.id == id)
}

/// The provider ids, for messages: `deepseek, openrouter`.
pub fn ids() -> String {
    PROVIDERS
        .iter()
        .map(|p| p.id)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The providers harness `harness` can hold a key login for.
pub fn of_harness(harness: &str) -> impl Iterator<Item = &'static Provider> + '_ {
    rows().filter(move |p| p.tools.contains(&harness))
}

/// Provider URL `url` with its scheme and host replaced by `base`
/// (`http://127.0.0.1:port`), its path kept: key checks against a mock.
pub fn on_base(base: &str, url: &str) -> String {
    let path = url
        .split_once("://")
        .and_then(|(_, rest)| rest.find('/').map(|i| &rest[i..]))
        .unwrap_or("/");
    format!("{}{path}", base.trim_end_matches('/'))
}

impl Provider {
    /// The key's format, as a sealed form field check.
    pub fn check(&self) -> crate::sealed::Check {
        let (prefix, min, max) = self.key;
        crate::sealed::Check {
            prefix: prefix.into(),
            min: Some(min),
            max: Some(max),
            chars: Some(crate::sealed::Chars::Nospace),
        }
    }

    /// The button and screen label: `Other…` for the custom row.
    pub fn pick_label(&self) -> String {
        match self.custom {
            true => format!("{}…", self.label),
            false => self.label.to_string(),
        }
    }

    /// The key check and the model list of this row for a runtime: a
    /// custom row's from the owner's `base` URL (`anthropic`: Claude Code's
    /// Anthropic-compatible one), else the row's own; `None` when a custom
    /// row has no base URL.
    pub fn calls(&self, base: Option<&str>, anthropic: bool) -> Option<(Call, Call)> {
        let call = |url: String, headers: Vec<(&'static str, &'static str)>| Call {
            url,
            auth: self.auth,
            headers,
            bad_key: self.bad_key.to_vec(),
        };
        if !self.custom {
            let h = self.headers.to_vec();
            return Some((
                call(self.key_check.into(), h.clone()),
                call(self.models.into(), h),
            ));
        }
        let base = base?.trim_end_matches('/');
        // Anthropic's list models call and its version header (`claude`
        // row of `PROVIDERS`, https://platform.claude.com/docs/en/api/models-list).
        let (url, h) = match anthropic {
            true => (
                format!("{base}/v1/models"),
                vec![("anthropic-version", "2026-10-21")],
            ),
            false => (format!("{base}/models"), vec![]),
        };
        Some((call(url.clone(), h.clone()), call(url, h)))
    }
}

/// The base URL `Other…` takes: `https://`, or `http://` to this host
/// (`localhost`, `127.0.0.1`, `[::1]`: a server on the node), with a host,
/// no credentials, query or fragment.
pub fn check_base_url(url: &str) -> anyhow::Result<()> {
    let url = url.trim();
    let rest = match (url.strip_prefix("https://"), url.strip_prefix("http://")) {
        (Some(r), _) => r,
        (None, Some(r)) => {
            let host = r.split(['/', ':']).next().unwrap_or("");
            let v6 = r.starts_with("[::1]");
            if !v6 && !matches!(host, "localhost" | "127.0.0.1") {
                anyhow::bail!(
                    "an http:// base URL is only for this node (localhost); use https://"
                );
            }
            r
        }
        _ => anyhow::bail!("the base URL starts with https://"),
    };
    let host = rest.split('/').next().unwrap_or("");
    if host.is_empty() || url.len() > 512 {
        anyhow::bail!("the base URL has no host");
    }
    if host.contains('@')
        || url.contains(['?', '#'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        anyhow::bail!("the base URL takes no credentials, query, fragment or spaces");
    }
    Ok(())
}

/// One `GET` to a provider with a key: where, and how the key goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    pub url: String,
    pub auth: Auth,
    pub headers: Vec<(&'static str, &'static str)>,
    /// Statuses that mean a wrong key.
    pub bad_key: Vec<u16>,
}

impl Call {
    /// A bearer call to `url` (401 and 403: a wrong key).
    pub fn bearer(url: &str) -> Call {
        Call {
            url: url.into(),
            auth: Auth::Bearer,
            headers: vec![],
            bad_key: vec![401, 403],
        }
    }

    /// This call with its scheme and host on `base` ([`on_base`]).
    pub fn on(mut self, base: Option<&str>) -> Call {
        if let Some(b) = base {
            self.url = on_base(b, &self.url);
        }
        self
    }

    #[allow(clippy::result_large_err)]
    fn get(&self, key: &str, timeout: Duration) -> Result<ureq::Response, ureq::Error> {
        let agent = ureq::AgentBuilder::new()
            .timeout(timeout)
            .redirects(0)
            .build();
        let mut r = agent.get(&self.url).set("Accept", "application/json");
        r = match self.auth {
            Auth::Bearer => r.set("Authorization", &format!("Bearer {key}")),
            Auth::Header(h) => r.set(h, key),
        };
        for (k, v) in &self.headers {
            r = r.set(k, v);
        }
        r.call()
    }
}

/// How long a key check may take: a runtime checks its keys one after
/// another within one probe (`runtime::PROBE_TIMEOUT`, 30 seconds).
pub const KEY_CHECK_TIMEOUT: Duration = Duration::from_secs(10);

/// What a key check found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyCheck {
    /// 200: the key works.
    Ok,
    /// A wrong-key status ([`Provider::bad_key`]): the provider refused
    /// the key.
    Bad(String),
    /// Anything else (429, 5xx, no answer): says nothing about the key.
    Unknown(String),
}

/// `s` without `key`, on one line, at most 200 characters.
fn redact(s: String, key: &str) -> String {
    let s = if key.is_empty() {
        s
    } else {
        s.replace(key, "<redacted>")
    };
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    s.chars().take(200).collect()
}

/// Checks `key` with `call`. The key is never in the outcome's text.
pub fn check_key(call: &Call, key: &str, timeout: Duration) -> KeyCheck {
    let short = |s: String| redact(s, key);
    match call.get(key, timeout) {
        Ok(resp) if resp.status() == 200 => KeyCheck::Ok,
        Ok(resp) => KeyCheck::Unknown(format!("HTTP {}", resp.status())),
        Err(ureq::Error::Status(code, resp)) if call.bad_key.contains(&code) => {
            let body = resp.into_string().unwrap_or_default();
            KeyCheck::Bad(short(format!("wrong API key (HTTP {code}) {body}")))
        }
        Err(ureq::Error::Status(code, resp)) => {
            let body = resp.into_string().unwrap_or_default();
            KeyCheck::Unknown(short(format!("HTTP {code} {body}")))
        }
        Err(e) => KeyCheck::Unknown(short(format!("no answer: {e}"))),
    }
}

/// How long a model list may take (OpenRouter's is a few hundred models).
pub const MODEL_LIST_TIMEOUT: Duration = Duration::from_secs(15);

/// The models `call` lists with `key`, in [`parse_models`] order; the
/// error (never with the key) when the call or its body failed.
pub fn list_models(
    call: &Call,
    list: ModelList,
    key: &str,
    timeout: Duration,
) -> std::result::Result<Vec<String>, String> {
    let body: serde_json::Value = match call.get(key, timeout) {
        Ok(resp) => resp
            .into_json()
            .map_err(|e| redact(format!("unreadable model list: {e}"), key))?,
        Err(ureq::Error::Status(code, _)) => return Err(format!("HTTP {code}")),
        Err(e) => return Err(redact(format!("no answer: {e}"), key)),
    };
    let models = parse_models(list, &body);
    match models.is_empty() {
        true => Err("the list has no models".into()),
        false => Ok(models),
    }
}

/// The model ids of model list `body` of shape `list`: OpenAI's `data[].id`
/// (newest first when every entry has `created`, else as listed), Gemini's
/// `models[].name` without `models/` for models that generate content.
/// Duplicates dropped.
pub fn parse_models(list: ModelList, body: &serde_json::Value) -> Vec<String> {
    let mut out: Vec<String> = match list {
        ModelList::Data => {
            let items = body["data"].as_array().cloned().unwrap_or_default();
            let mut items: Vec<(Option<i64>, String)> = items
                .iter()
                .filter_map(|m| Some((m["created"].as_i64(), m["id"].as_str()?.to_string())))
                .collect();
            if items.iter().all(|(c, _)| c.is_some()) {
                items.sort_by_key(|i| std::cmp::Reverse(i.0));
            }
            items.into_iter().map(|(_, id)| id).collect()
        }
        ModelList::Gemini => body["models"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|m| {
                m["supportedGenerationMethods"]
                    .as_array()
                    .is_some_and(|g| g.iter().any(|x| x == "generateContent"))
            })
            .filter_map(|m| m["name"].as_str())
            .map(|n| n.strip_prefix("models/").unwrap_or(n).to_string())
            .collect(),
    };
    let mut seen = std::collections::BTreeSet::new();
    out.retain(|m| !m.is_empty() && m.len() <= 200 && seen.insert(m.clone()));
    out
}

/// The models a pick offers: `suggested` first (when set), then `listed`
/// without it, at most [`MODELS_MAX`].
pub fn choices(suggested: &str, listed: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if !suggested.is_empty() {
        out.push(suggested.to_string());
    }
    out.extend(listed.iter().filter(|m| *m != suggested).cloned());
    out.truncate(MODELS_MAX);
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// A local stand-in for a provider: answers every request 200 when it
    /// carries the key `good` (as a bearer or in any header), else 401, and
    /// reports each request line and its headers.
    pub(crate) fn mock(good: &'static str) -> (String, std::sync::mpsc::Receiver<String>) {
        mock_with(good, |_| {
            (200, r#"{"object":"list","data":[]}"#.to_string())
        })
    }

    /// [`mock`] answering a request with the key by `answer(request line)`:
    /// a status and a JSON body.
    pub(crate) fn mock_with(
        good: &'static str,
        answer: impl Fn(&str) -> (u16, String) + Send + 'static,
    ) -> (String, std::sync::mpsc::Receiver<String>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut head = String::new();
                loop {
                    let mut line = String::new();
                    if r.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    head.push_str(&line);
                }
                let ok = head.lines().skip(1).any(|l| {
                    let v = l.split_once(':').map_or("", |(_, v)| v.trim());
                    v == good || v == format!("Bearer {good}")
                });
                let (status, body) = match ok {
                    true => answer(head.lines().next().unwrap_or("")),
                    false => (401, r#"{"error":"invalid key"}"#.to_string()),
                };
                let reason = if status == 200 { "OK" } else { "Error" };
                let _ = write!(
                    s,
                    "HTTP/1.1 {status} {reason}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = tx.send(head);
            }
        });
        (base, rx)
    }

    #[test]
    fn every_provider_row_is_complete() {
        let mut ids = std::collections::BTreeSet::new();
        for p in PROVIDERS {
            let n = p.id;
            assert!(ids.insert(n), "{n}: ids are unique");
            crate::db::validate_name("provider", n).unwrap();
            assert!(!p.label.is_empty(), "{n}");
            assert_eq!(p.custom, p.default_model.is_empty(), "{n}: default model");
            assert_eq!(p.custom, p.console.is_empty(), "{n}: console");
            assert_eq!(p.custom, p.key_check.is_empty(), "{n}: key check");
            assert_eq!(p.custom, p.models.is_empty(), "{n}: model list");
            crate::sealed::check_env_name(p.env).unwrap();
            assert!(p.env.ends_with("_API_KEY"), "{n}: env");
            let (_, min, max) = p.key;
            assert!(0 < min && min < max, "{n}: key length");
            for u in [p.balance, p.anthropic_url].into_iter().flatten().chain(
                [p.key_check, p.models]
                    .into_iter()
                    .filter(|u| !u.is_empty()),
            ) {
                assert!(u.starts_with("https://"), "{n}: {u}");
            }
            assert!(!p.bad_key.is_empty(), "{n}: bad key statuses");
            assert!(!p.tools.is_empty(), "{n}: tools");
            for t in p.tools {
                let h = crate::harness::get(t).unwrap_or_else(|| panic!("{n}: tool {t}"));
                assert!(h.takes_provider(p), "{n}: {t} takes it");
            }
            let claude = p.tools.contains(&"claude-code") && !p.custom;
            assert_eq!(claude, p.anthropic_url.is_some(), "{n}: anthropic_url");
            assert_eq!(claude, p.claude_models.is_some(), "{n}: claude_models");
            // No two rows share a key file.
            assert_eq!(PROVIDERS.iter().filter(|q| q.env == p.env).count(), 1);
        }
        assert_eq!(PROVIDERS.iter().filter(|p| p.custom).count(), 1);
        assert_eq!(get(OTHER).map(|p| p.custom), Some(true));
    }

    /// Each row's key check and model list, against a local mock on the
    /// row's own path: 200 is a working key, the row's wrong-key status a
    /// wrong one, and the key goes as the row says, with its headers.
    #[test]
    fn each_provider_key_check_on_a_mock() {
        for p in PROVIDERS.iter().filter(|p| !p.custom) {
            let wrong = *p.bad_key.first().unwrap();
            let (base, seen) = mock_with("good-key-123", move |line| match line.contains("bad") {
                true => (wrong, "{}".into()),
                false => (200, r#"{"data":[],"models":[]}"#.into()),
            });
            let (check, models) = p.calls(None, false).unwrap();
            let check = check.on(Some(&base));
            assert_eq!(
                check_key(&check, "good-key-123", KEY_CHECK_TIMEOUT),
                KeyCheck::Ok,
                "{}",
                p.id
            );
            let head = seen.recv().unwrap();
            let path = p.key_check.splitn(4, '/').nth(3).unwrap();
            assert!(
                head.starts_with(&format!("GET /{path} HTTP/1.1")),
                "{}: {head}",
                p.id
            );
            let auth = match p.auth {
                Auth::Bearer => "authorization: Bearer good-key-123".to_string(),
                Auth::Header(h) => format!("{h}: good-key-123"),
            };
            let lower = head.to_lowercase();
            assert!(lower.contains(&auth.to_lowercase()), "{}: {head}", p.id);
            for (k, v) in p.headers {
                assert!(
                    lower.contains(&format!("{k}: {v}").to_lowercase()),
                    "{}: {k}",
                    p.id
                );
            }
            match check_key(&check, "bad-key-456", KEY_CHECK_TIMEOUT) {
                KeyCheck::Bad(m) => {
                    assert!(m.contains("wrong API key (HTTP 401)"), "{m}");
                    assert!(!m.contains("bad-key-456"), "{m}");
                }
                other => panic!("{}: {other:?}", p.id),
            }
            let _ = seen.recv();
            // The model list goes to the row's own path, with the key.
            let models = models.on(Some(&base));
            let _ = list_models(&models, p.list, "good-key-123", KEY_CHECK_TIMEOUT);
            let head = seen.recv().unwrap();
            let path = p.models.splitn(4, '/').nth(3).unwrap();
            assert!(
                head.starts_with(&format!("GET /{path} HTTP/1.1")),
                "{}: {head}",
                p.id
            );
            assert!(
                head.to_lowercase().contains(&auth.to_lowercase()),
                "{}",
                p.id
            );
        }
        // Nobody answering says nothing about the key.
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/models", l.local_addr().unwrap());
        drop(l);
        assert!(matches!(
            check_key(&Call::bearer(&url), "k", Duration::from_secs(2)),
            KeyCheck::Unknown(_)
        ));
    }

    /// Gemini answers a wrong key with 400 (`API_KEY_INVALID`, live
    /// 20261201): a wrong key for that row, unknown for the others.
    #[test]
    fn a_400_is_a_wrong_key_only_where_the_row_says() {
        // The body Gemini sent for a wrong key (live, 20261201).
        let body = r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT","details":[{"@type":"type.googleapis.com/google.rpc.ErrorInfo","reason":"API_KEY_INVALID","domain":"googleapis.com"}]}}"#;
        let (base, _seen) = mock_with("k-123", move |_| (400, body.into()));
        let google = get("google").unwrap();
        let (check, _) = google.calls(None, false).unwrap();
        match check_key(&check.on(Some(&base)), "k-123", KEY_CHECK_TIMEOUT) {
            KeyCheck::Bad(m) => assert!(m.contains("wrong API key (HTTP 400)"), "{m}"),
            other => panic!("{other:?}"),
        }
        let (check, _) = get("openai").unwrap().calls(None, false).unwrap();
        assert!(matches!(
            check_key(&check.on(Some(&base)), "k-123", KEY_CHECK_TIMEOUT),
            KeyCheck::Unknown(_)
        ));
    }

    /// Each row's model list, parsed from its provider's documented
    /// example response.
    #[test]
    fn model_lists_parse_each_providers_documented_shape() {
        let parse = |id: &str, body: &str| {
            let p = get(id).unwrap();
            parse_models(p.list, &serde_json::from_str(body).unwrap())
        };
        // https://api-docs.deepseek.com/api/list-models (example response,
        // no `created`: kept as listed).
        let deepseek = r#"{"object":"list","data":[
            {"id":"deepseek-flash","object":"model","owned_by":"deepseek","name":"DeepSeek-V4.1-Flash","context_window":1048576},
            {"id":"deepseek-v4-pro","object":"model","owned_by":"deepseek","name":"DeepSeek-V4-Pro"}]}"#;
        assert_eq!(
            parse("deepseek", deepseek),
            ["deepseek-flash", "deepseek-v4-pro"]
        );
        // https://developers.openai.com/api/reference/resources/models/methods/list
        // (example response): newest `created` first.
        let openai = r#"{"object":"list","data":[
            {"id":"model-id-0","object":"model","created":1686935002,"owned_by":"organization-owner","shutdown_date":null},
            {"id":"model-id-1","object":"model","created":1686935004,"owned_by":"organization-owner","shutdown_date":null},
            {"id":"model-id-2","object":"model","created":1686935003,"owned_by":"openai","shutdown_date":"2026-10-23"}]}"#;
        assert_eq!(
            parse("openai", openai),
            ["model-id-1", "model-id-2", "model-id-0"]
        );
        // https://platform.claude.com/docs/en/api/models-list (example
        // response; `created_at` is a date, the list is newest first).
        let anthropic = r#"{"data":[
            {"id":"claude-opus-5-5","created_at":"2026-09-21T00:00:00Z","display_name":"Claude Opus 5.5","lifecycle":"active","line":"opus","type":"model"},
            {"id":"claude-sonnet-5-5","created_at":"2026-09-01T00:00:00Z","display_name":"Claude Sonnet 5.5","type":"model"}],
            "first_id":"claude-opus-5-5","has_more":false,"last_id":"claude-sonnet-5-5"}"#;
        assert_eq!(
            parse("anthropic", anthropic),
            ["claude-opus-5-5", "claude-sonnet-5-5"]
        );
        // https://aistudio.google.com/api-reference/models/list-models
        // (Model: `name` "models/{model}", `supportedGenerationMethods`):
        // only models that generate content, without `models/`.
        let google = r#"{"models":[
            {"name":"models/gemini-1.5-flash-001","baseModelId":"gemini-1.5-flash","version":"001","displayName":"Gemini 1.5 Flash","supportedGenerationMethods":["generateContent","countTokens"]},
            {"name":"models/text-embedding-004","baseModelId":"text-embedding","version":"004","supportedGenerationMethods":["embedContent"]}],
            "nextPageToken":"x"}"#;
        assert_eq!(parse("google", google), ["gemini-1.5-flash-001"]);
        // https://openrouter.ai/docs/api-reference/models/get-models
        // (`data[]` with `id`, `created`, `supported_parameters`).
        let openrouter = r#"{"data":[
            {"id":"openai/gpt-4","canonical_slug":"openai/gpt-4","name":"GPT-4","created":1692901234,"supported_parameters":["tools","temperature"]},
            {"id":"deepseek/deepseek-v4-flash","name":"DeepSeek V4 Flash","created":1792901234,"supported_parameters":["tools"]}]}"#;
        assert_eq!(
            parse("openrouter", openrouter),
            ["deepseek/deepseek-v4-flash", "openai/gpt-4"]
        );
        // An OpenAI-compatible server (`Other…`) lists the OpenAI way.
        let other = r#"{"object":"list","data":[{"id":"qwen2.5-coder:7b","object":"model"}]}"#;
        assert_eq!(parse(OTHER, other), ["qwen2.5-coder:7b"]);
        // Nothing to list.
        assert!(parse("openai", r#"{"error":{}}"#).is_empty());
    }

    #[test]
    fn a_pick_offers_the_suggested_model_first() {
        let listed: Vec<String> = ["b", "a", "c"].iter().map(|s| s.to_string()).collect();
        assert_eq!(choices("a", &listed), ["a", "b", "c"]);
        assert_eq!(choices("z", &listed), ["z", "b", "a", "c"]);
        assert_eq!(choices("", &listed), ["b", "a", "c"]);
        let many: Vec<String> = (0..100).map(|i| format!("m{i}")).collect();
        assert_eq!(choices("", &many).len(), MODELS_MAX);
    }

    /// A model list over the network: the listed models on 200, the
    /// status when the provider refused, never the key.
    #[test]
    fn list_models_on_a_mock() {
        let (base, _seen) = mock_with("good-key-123", |_| {
            (
                200,
                r#"{"data":[{"id":"m1","created":1},{"id":"m2","created":2}]}"#.into(),
            )
        });
        let call = Call::bearer(&format!("{base}/v1/models"));
        assert_eq!(
            list_models(&call, ModelList::Data, "good-key-123", KEY_CHECK_TIMEOUT).unwrap(),
            ["m2", "m1"]
        );
        let e = list_models(&call, ModelList::Data, "bad-key-456", KEY_CHECK_TIMEOUT).unwrap_err();
        assert_eq!(e, "HTTP 401");
        let (base, _seen) = mock_with("good-key-123", |_| (200, "{}".into()));
        let call = Call::bearer(&format!("{base}/models"));
        assert!(list_models(&call, ModelList::Data, "good-key-123", KEY_CHECK_TIMEOUT).is_err());
    }

    /// `Other…`: the key check and model list on the owner's base URL,
    /// OpenAI's `<base>/models` or, for Claude Code, Anthropic's
    /// `<base>/v1/models`; only https, or http to this node.
    #[test]
    fn other_takes_a_base_url() {
        let p = get(OTHER).unwrap();
        assert!(p.calls(None, false).is_none());
        let (check, models) = p.calls(Some("https://llm.example.com/v1/"), false).unwrap();
        assert_eq!(check.url, "https://llm.example.com/v1/models");
        assert_eq!(models, check);
        assert_eq!(check.auth, Auth::Bearer);
        assert!(check.headers.is_empty());
        let (check, _) = p
            .calls(Some("https://gw.example.com/anthropic"), true)
            .unwrap();
        assert_eq!(check.url, "https://gw.example.com/anthropic/v1/models");
        assert_eq!(check.headers, [("anthropic-version", "2026-10-21")]);
        for ok in [
            "https://llm.example.com/v1",
            "http://localhost:11434/v1",
            "http://127.0.0.1:8000",
            "http://[::1]:8000/v1",
        ] {
            check_base_url(ok).unwrap_or_else(|e| panic!("{ok}: {e}"));
        }
        for bad in [
            "llm.example.com",
            "http://llm.example.com/v1",
            "https://",
            "https://user:pw@llm.example.com",
            "https://llm.example.com/v1?key=1",
            "ftp://llm.example.com",
            "https://llm.example.com/ v1",
        ] {
            assert!(check_base_url(bad).is_err(), "{bad}");
        }
        assert_eq!(p.pick_label(), "Other…");
        assert_eq!(get("openai").unwrap().pick_label(), "OpenAI");
    }

    #[test]
    fn harness_providers() {
        let ids = |h: &str| of_harness(h).map(|p| p.id).collect::<Vec<_>>();
        assert_eq!(ids("claude-code"), ["deepseek", "openrouter", OTHER]);
        let table = [
            "deepseek",
            "openrouter",
            "openai",
            "anthropic",
            "google",
            OTHER,
        ];
        assert_eq!(ids("opencode"), table);
        assert_eq!(ids("pi"), table);
        assert!(ids("codex").is_empty());
        assert_eq!(get("deepseek").unwrap().env, "DEEPSEEK_API_KEY");
        assert_eq!(get("google").unwrap().env, "GEMINI_API_KEY");
        assert!(get("anthropic").is_some_and(|p| !p.tools.contains(&"claude-code")));
    }
}
