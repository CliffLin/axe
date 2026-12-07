//! Owner attention across the whole install: the portal's Attention view
//! (task 2859, decision store doc `harvis/docs/decisions/axe-attention-view.md`,
//! option A). One unit is one thing the owner did, read from logs axe
//! already keeps; nothing new is stored:
//!
//! - a Telegram message the owner sent any bot (`bot_messages`, inbound,
//!   from `[telegram] owner_user_id`): `message` (text, photo, file, ...),
//!   `voice` (voice note, audio, video note), `press` (a button) or
//!   `reaction`. An edit of a message already sent is not counted again;
//! - an `approval` a person gave outside Telegram (portal or CLI). A bot's
//!   `axe task approve` on the owner's message is that message, already
//!   counted, so approvals by `bot:` actors are left out.
//!
//! Asks (escalations and cards, [`crate::ask`]) are the demand side: what
//! bots asked of the owner, split by the owner's rating into needed,
//! avoidable (`could_decide`, `should_not_exist`) and unrated. Weekly goal
//! attention budgets come from [`crate::goal`].
use std::collections::BTreeMap;

use anyhow::{bail, Result};
use chrono_tz::Tz;
use rusqlite::{params, Connection};
use serde::Serialize;

use crate::bot::{epoch_of, ts};

/// Interaction kinds, in display order.
pub const KINDS: [&str; 5] = ["message", "voice", "press", "reaction", "approval"];
/// Ask rating groups, in display order.
pub const RATINGS: [&str; 3] = ["needed", "avoidable", "unrated"];
/// The bot key of an approval or ask with no bot (a task no bot owns).
pub const NO_BOT: &str = crate::usage::NO_BOT;

/// The interaction kind of an inbound message kind; `None` is not counted.
pub fn kind_of(message_kind: &str) -> Option<&'static str> {
    match message_kind {
        "edit" => None,
        "button" => Some("press"),
        "reaction" => Some("reaction"),
        "voice" | "audio" | "video_note" => Some("voice"),
        _ => Some("message"),
    }
}

/// The rating group of an ask's rating.
pub fn rating_group(rating: Option<&str>) -> &'static str {
    match rating {
        Some("needed") => "needed",
        Some(r) if crate::ask::wasted(r) => "avoidable",
        _ => "unrated",
    }
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Tally {
    pub interactions: u64,
    /// Interactions per kind ([`KINDS`]).
    pub kinds: BTreeMap<String, u64>,
    pub asks: u64,
    /// Asks per rating group ([`RATINGS`]).
    pub ratings: BTreeMap<String, u64>,
}

impl Tally {
    fn interaction(&mut self, kind: &str) {
        self.interactions += 1;
        *self.kinds.entry(kind.into()).or_default() += 1;
    }
    fn ask(&mut self, group: &str) {
        self.asks += 1;
        *self.ratings.entry(group.into()).or_default() += 1;
    }
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Bucket {
    /// Epoch seconds, `[start, end)`.
    pub start: i64,
    pub end: i64,
    #[serde(flatten)]
    pub tally: Tally,
    /// Interactions per bot.
    pub bots: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct GoalBudget {
    pub name: String,
    pub project: String,
    /// Units spent over the 7 days before now ([`crate::goal::attention`]).
    pub spent: i64,
    pub week: i64,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Stats {
    pub since: i64,
    pub until: i64,
    pub total: Tally,
    /// Per bot, the bots with any interaction or ask in the period.
    pub bots: BTreeMap<String, Tally>,
    /// Rated asks that were needed, of all rated; `None` with none rated.
    pub needed_share: Option<f64>,
    /// Present when asked with `step_days`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series: Option<Series>,
    /// Active goals with a weekly attention budget.
    pub goals: Vec<GoalBudget>,
    /// Every bot with an interaction or ask in the period, for the filter.
    pub bot_options: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, PartialEq)]
pub struct Series {
    pub step_days: i64,
    pub buckets: Vec<Bucket>,
}

#[derive(Debug, Default, Clone)]
pub struct Query<'a> {
    pub since: i64,
    pub until: i64,
    /// Bucket width in calendar days of `tz`; no series when `None`.
    pub step_days: Option<i64>,
    pub tz: Option<Tz>,
    /// The owner's Telegram user id; `None` counts every inbound message.
    pub owner: Option<i64>,
    /// Only this bot (interactions and asks).
    pub bot: Option<&'a str>,
    /// Now, for the goal budgets' 7-day window.
    pub now: i64,
}

/// One counted interaction: when, which bot, which kind.
struct Event {
    at: i64,
    bot: String,
    kind: &'static str,
}

/// The owner's interactions in `[since, until)`, oldest first.
fn interactions(conn: &Connection, q: &Query) -> Result<Vec<Event>> {
    let mut out = Vec::new();
    // `at` is fixed-width UTC, so string bounds select the window.
    let mut stmt = conn.prepare(
        "SELECT b.name, m.kind, m.at FROM bot_messages m JOIN bots b ON b.id=m.bot_id
         WHERE m.direction='in' AND m.at >= ?1 AND m.at < ?2
           AND (?3 IS NULL OR m.from_id=?3)",
    )?;
    let mut rows = stmt.query(params![ts(q.since), ts(q.until), q.owner])?;
    while let Some(r) = rows.next()? {
        let kind: String = r.get(1)?;
        let (Some(kind), Some(at)) = (kind_of(&kind), epoch_of(&r.get::<_, String>(2)?)) else {
            continue;
        };
        out.push(Event {
            at,
            bot: r.get(0)?,
            kind,
        });
    }
    let mut stmt = conn.prepare(
        "SELECT e.at, t.owner FROM events e JOIN tasks t ON t.id=e.task_id
         WHERE e.kind='approval' AND e.actor NOT LIKE 'bot:%'",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let Some(at) = epoch_of(&r.get::<_, String>(0)?) else {
            continue;
        };
        if at < q.since || at >= q.until {
            continue;
        }
        let owner: Option<String> = r.get(1)?;
        let bot = owner
            .as_deref()
            .and_then(|o| o.strip_prefix("bot:"))
            .unwrap_or(NO_BOT)
            .to_string();
        out.push(Event {
            at,
            bot,
            kind: "approval",
        });
    }
    if let Some(b) = q.bot {
        out.retain(|e| e.bot == b);
    }
    out.sort_by_key(|e| e.at);
    Ok(out)
}

/// Owner attention over `[since, until)`: interactions by bot and kind, asks
/// by rating, per bucket of `step_days` local calendar days when asked.
pub fn stats(conn: &Connection, q: &Query) -> Result<Stats> {
    if q.since >= q.until {
        bail!("since must be before until");
    }
    let tz = q.tz.unwrap_or(Tz::UTC);
    let mut buckets: Vec<Bucket> = match q.step_days {
        None => Vec::new(),
        Some(d) => {
            let mut out = Vec::new();
            let mut start = q.since;
            for i in 1.. {
                if start >= q.until {
                    break;
                }
                let end = crate::usage::add_local_days(q.since, i * d, tz).min(q.until);
                out.push(Bucket {
                    start,
                    end,
                    ..Default::default()
                });
                start = end;
            }
            out
        }
    };
    let slot = |b: &[Bucket], at: i64| b.partition_point(|b| b.end <= at);
    let mut out = Stats {
        since: q.since,
        until: q.until,
        ..Default::default()
    };
    for e in interactions(conn, q)? {
        out.total.interaction(e.kind);
        out.bots
            .entry(e.bot.clone())
            .or_default()
            .interaction(e.kind);
        let i = slot(&buckets, e.at);
        if let Some(b) = buckets.get_mut(i) {
            b.tally.interaction(e.kind);
            *b.bots.entry(e.bot).or_default() += 1;
        }
    }
    let asks = crate::ask::list(
        conn,
        &crate::ask::Filter {
            since: q.since,
            until: q.until,
            bot: q.bot,
            ..Default::default()
        },
    )?;
    for a in &asks {
        let group = rating_group(a.rating.as_deref());
        out.total.ask(group);
        let bot = a.bot.clone().unwrap_or_else(|| NO_BOT.into());
        out.bots.entry(bot).or_default().ask(group);
        if let Some(i) = epoch_of(&a.at).map(|t| slot(&buckets, t)) {
            let Some(b) = buckets.get_mut(i) else {
                continue;
            };
            b.tally.ask(group);
        }
    }
    let rated = |g: &str| out.total.ratings.get(g).copied().unwrap_or(0);
    let all = rated("needed") + rated("avoidable");
    out.needed_share = (all > 0).then(|| rated("needed") as f64 / all as f64);
    out.bot_options = out.bots.keys().cloned().collect();
    out.series = q.step_days.map(|step_days| Series { step_days, buckets });
    let spent = crate::goal::attention(conn, q.now - 7 * 86_400, q.now + 1)?;
    out.goals = crate::goal::list(conn, None, Some("active"))?
        .into_iter()
        .filter(|g| q.bot.is_none_or(|b| g.bots.iter().any(|n| n == b)))
        .filter_map(|g| {
            Some(GoalBudget {
                spent: spent.get(&g.name).copied().unwrap_or(0),
                week: g.budget_attention_week?,
                name: g.name,
                project: g.project,
            })
        })
        .collect();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_map_message_kinds() {
        assert_eq!(kind_of("text"), Some("message"));
        assert_eq!(kind_of("photo"), Some("message"));
        assert_eq!(kind_of("document"), Some("message"));
        assert_eq!(kind_of("voice"), Some("voice"));
        assert_eq!(kind_of("button"), Some("press"));
        assert_eq!(kind_of("reaction"), Some("reaction"));
        assert_eq!(kind_of("edit"), None);
    }

    #[test]
    fn ratings_group() {
        assert_eq!(rating_group(Some("needed")), "needed");
        assert_eq!(rating_group(Some("could_decide")), "avoidable");
        assert_eq!(rating_group(Some("should_not_exist")), "avoidable");
        assert_eq!(rating_group(None), "unrated");
    }
}
