//! The Antigravity (`agy`) model selections axe saves: a `use` entry's model
//! and effort are checked against what the pinned `agy` accepts, so a rule or
//! wake never names a model the CLI rejects before the run starts (a bot
//! paused itself that way, task 2840).

use anyhow::{bail, Result};

/// Model families and their efforts, as `agy models` lists them on 1.5.22
/// (the pinned CLI, [`crate::harness`]): each slug is `<family>-<effort>`
/// (`gemini-4-neon-medium`, label "Gemini 4 Neon (Medium)"). The same CLI
/// also takes the bare family with or without `--effort` (`--model
/// gemini-4-neon --effort medium`), the label, and a slug with its own
/// effort as `--effort`; it rejects anything else before any model call
/// ("is not recognized as a known model", "has no \"max\" effort",
/// "conflicts with --effort", "--effort is not supported for model"),
/// observed in a scratch home in API-key mode (task 2840). Update with the
/// pin.
pub const MODELS: &[(&str, &[&str])] = &[
    ("gemini-4-neon", &["low", "medium", "high", "xhigh"]),
    ("gemini-4-carbon", &["low", "medium", "high"]),
    ("gemini-4-hydrogen", &["low", "medium", "high", "xhigh"]),
    ("gemini-4-argon", &["low", "medium", "high"]),
    ("gemini-3.8-flash", &["low", "medium", "high"]),
    ("gemini-3.7-flash", &["low", "medium", "high"]),
    ("gemini-3.6-flash", &["low", "medium", "high"]),
    ("gemini-3.1-pro", &["low", "high"]),
];

/// Every effort `agy --effort` takes (`agy help`: low|medium|high|xhigh|max).
const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// Lowercase, with each run of other characters one `-`: a label
/// (`Gemini 4 Neon (Medium)`) becomes its slug (`gemini-4-neon-medium`).
pub(crate) fn slugify(s: &str) -> String {
    let mut id = String::new();
    for c in s.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '.' {
            id.push(c.to_ascii_lowercase());
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    id.trim_end_matches('-').to_string()
}

fn known() -> String {
    MODELS
        .iter()
        .map(|(f, _)| *f)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The model and effort to save for an Antigravity `use` entry: the model
/// as its slug, `gemini-4-neon-medium` for `neon` with effort `medium`, a
/// short name (`neon`, `3.8-flash`, `pro`) or a label taken as the one family
/// it names; the effort as given. Errors, in plain words, when `agy` would
/// reject the selection: an unknown or ambiguous model, an effort the model
/// does not have, or a slug whose effort differs from the entry's.
pub fn normalize(
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<(Option<String>, Option<String>)> {
    let effort = effort.map(|e| e.trim().to_ascii_lowercase());
    if let Some(e) = &effort {
        if !EFFORTS.contains(&e.as_str()) {
            bail!(
                "Antigravity has no effort {e:?} (one of {})",
                EFFORTS.join(", ")
            );
        }
    }
    let Some(raw) = model else {
        // agy's default model depends on the account's plan: no check.
        return Ok((None, effort));
    };
    let id = slugify(raw);
    let (base, suffix) = EFFORTS
        .iter()
        .find_map(|e| Some((id.strip_suffix(&format!("-{e}"))?, Some(e.to_string()))))
        .unwrap_or((id.as_str(), None));
    let matches: Vec<&(&str, &[&str])> = MODELS
        .iter()
        .filter(|(f, _)| {
            *f == base
                || f.strip_prefix("gemini-") == Some(base)
                || f.ends_with(&format!("-{base}"))
        })
        .collect();
    let (family, efforts) = match matches.as_slice() {
        [one] => **one,
        [] => bail!(
            "Antigravity has no model {raw:?}: use one of {} with an effort \
             (gemini-4-neon-medium, or model gemini-4-neon and effort medium)",
            known()
        ),
        many => bail!(
            "Antigravity model {raw:?} could be {}: name one",
            many.iter()
                .map(|(f, _)| *f)
                .collect::<Vec<_>>()
                .join(" or ")
        ),
    };
    let effort_of_model = suffix;
    let chosen = match (&effort_of_model, &effort) {
        (Some(m), Some(e)) if m != e => bail!(
            "Antigravity model {raw:?} is effort {m}, not {e}: drop one of them \
             or make them the same"
        ),
        (m, e) => m.clone().or(e.clone()),
    };
    if let Some(e) = &chosen {
        if !efforts.contains(&e.as_str()) {
            bail!(
                "Antigravity {family} has no effort {e} (it has {})",
                efforts.join(", ")
            );
        }
    }
    let model = match &chosen {
        Some(e) => format!("{family}-{e}"),
        None => family.to_string(),
    };
    Ok((Some(model), effort))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(model: Option<&str>, effort: Option<&str>) -> (Option<String>, Option<String>) {
        normalize(model, effort).unwrap()
    }

    #[test]
    fn short_names_and_labels_become_slugs() {
        let s = |m: &str, e: Option<&str>| ok(Some(m), e).0.unwrap();
        // The incident: `antigravity:neon:medium`.
        assert_eq!(
            ok(Some("neon"), Some("medium")),
            (Some("gemini-4-neon-medium".into()), Some("medium".into()))
        );
        assert_eq!(s("Gemini 4 Neon (Medium)", None), "gemini-4-neon-medium");
        assert_eq!(
            s("Gemini 4 Neon (XHigh)", Some("xhigh")),
            "gemini-4-neon-xhigh"
        );
        assert_eq!(
            s("gemini-4-neon-medium", Some("medium")),
            "gemini-4-neon-medium"
        );
        assert_eq!(s("gemini-4-neon", Some("high")), "gemini-4-neon-high");
        assert_eq!(s("GEMINI-4-NEON-LOW", None), "gemini-4-neon-low");
        assert_eq!(s("4-neon", Some("low")), "gemini-4-neon-low");
        assert_eq!(s("3.8-flash", Some("low")), "gemini-3.8-flash-low");
        assert_eq!(s("pro", Some("high")), "gemini-3.1-pro-high");
        assert_eq!(s("neon-high", None), "gemini-4-neon-high");
        // A bare family runs at agy's default effort.
        assert_eq!(s("neon", None), "gemini-4-neon");
        assert_eq!(ok(None, Some("high")), (None, Some("high".into())));
        assert_eq!(ok(None, None), (None, None));
    }

    #[test]
    fn what_agy_rejects_is_rejected_in_plain_words() {
        let err = |m: Option<&str>, e: Option<&str>| normalize(m, e).unwrap_err().to_string();
        assert!(err(Some("no-such-model"), None).contains("has no model \"no-such-model\""));
        assert!(err(Some("flash"), None).contains("could be gemini-3.8-flash or"));
        assert_eq!(
            err(Some("neon"), Some("max")),
            "Antigravity gemini-4-neon has no effort max (it has low, medium, high, xhigh)"
        );
        assert!(err(Some("gemini-3.1-pro"), Some("medium")).contains("(it has low, high)"));
        assert!(err(Some("gemini-4-carbon-xhigh"), None).contains("no effort xhigh"));
        assert!(
            err(Some("gemini-4-neon-medium"), Some("high")).contains("is effort medium, not high")
        );
        assert!(err(None, Some("turbo")).contains("no effort \"turbo\""));
    }
}
