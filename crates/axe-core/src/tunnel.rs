//! Tunnels: a bot's or a task's local web app, opened to the owner's
//! browser on its own host `t-<id>{sep}D` (`hosts.rs`).
//!
//! The server keeps each tunnel (target, owner, expiry, state) and its
//! lifecycle events (`add`, `extend`, `close`, `expire`, with the actor, as
//! task events). A tunnel is open until it is closed (`axe tunnel rm`, or its
//! task is done, [`close_owned`]) or its expiry passes ([`expire_due`]).
//! Tunnels exist only on a server with `[server] domain` and `[tunnels]`
//! not turned off ([`crate::config::Config::tunnels_enabled`]).
use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::db::{self, Actor};

/// v28: additive, so a database lowered to `user_version` 27 still opens
/// with that binary and upgrades again in place.
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tunnels (
 id TEXT PRIMARY KEY, name TEXT, owner TEXT NOT NULL, node TEXT,
 target TEXT NOT NULL,
 host_header TEXT NOT NULL CHECK (host_header IN ('target','preserve')),
 expires_at TEXT NOT NULL, created_by TEXT NOT NULL, created_at TEXT NOT NULL,
 closed_at TEXT,
 state TEXT NOT NULL CHECK (state IN ('open','closed','expired'))
);
CREATE INDEX IF NOT EXISTS tunnels_by_state ON tunnels(state, expires_at);
CREATE TABLE IF NOT EXISTS tunnel_events (
 id INTEGER PRIMARY KEY, tunnel_id TEXT NOT NULL REFERENCES tunnels(id),
 at TEXT NOT NULL, actor TEXT NOT NULL, session TEXT,
 kind TEXT NOT NULL CHECK (kind IN ('add','extend','close','expire')),
 from_value TEXT, to_value TEXT, body TEXT
);
CREATE INDEX IF NOT EXISTS tunnel_events_by_tunnel ON tunnel_events(tunnel_id, id);";

/// Characters of a tunnel id: lowercase letters and digits, never `-`, so
/// a cloud host `t-<id>-<uid>` splits at its first and last `-`.
const ID_CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
pub const ID_LEN: usize = 10;
/// The longest name a tunnel takes.
pub const NAME_MAX: usize = 64;
/// A tunnel's life when the server config names none: 24 hours.
pub const DEFAULT_TTL: i64 = 86_400;
/// Who expires tunnels on the server's clock.
pub const EXPIRER: &str = "server";

/// Fixed-width UTC times, so string order is time order in SQL.
const FORMAT: &[time::format_description::FormatItem<'static>] =
    time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");

/// `epoch` as a stored time.
pub fn at(epoch: i64) -> String {
    OffsetDateTime::from_unix_timestamp(epoch)
        .unwrap_or(OffsetDateTime::UNIX_EPOCH)
        .format(FORMAT)
        .expect("UTC formatting cannot fail")
}

/// A stored time as epoch seconds.
pub fn epoch_of(at: &str) -> Result<i64> {
    let t = time::PrimitiveDateTime::parse(at, FORMAT)
        .with_context(|| format!("bad stored time {at:?}"))?;
    Ok(t.assume_utc().unix_timestamp())
}

/// A new random id: [`ID_LEN`] characters of `[a-z0-9]`.
pub fn new_id() -> String {
    let mut out = String::with_capacity(ID_LEN);
    while out.len() < ID_LEN {
        let mut b = [0u8; 16];
        rand_core::RngCore::fill_bytes(&mut rand_core::OsRng, &mut b);
        // 252 = 7 * 36: rejecting the rest keeps every character equally likely.
        for x in b.into_iter().filter(|x| *x < 252) {
            if out.len() < ID_LEN {
                out.push(ID_CHARS[usize::from(x) % ID_CHARS.len()] as char);
            }
        }
    }
    out
}

/// Whether `id` can be a tunnel id: 1-32 characters of `[a-z0-9]`.
pub fn valid_id(id: &str) -> bool {
    (1..=32).contains(&id.len()) && id.bytes().all(|b| ID_CHARS.contains(&b))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Tunnel {
    pub id: String,
    pub name: Option<String>,
    /// `bot:<name>` or `task:<N>`: what it belongs to and closes with.
    pub owner: String,
    /// The node that binds the target: the one connected when it was added.
    pub node: Option<String>,
    /// `http://<host>:<port>` on the node.
    pub target: String,
    /// `target` (the app sees the target's host) or `preserve`.
    pub host_header: String,
    pub expires_at: String,
    pub created_by: String,
    pub created_at: String,
    pub closed_at: Option<String>,
    /// `open`, `closed` or `expired`.
    pub state: String,
}

impl Tunnel {
    fn from_row(r: &rusqlite::Row) -> rusqlite::Result<Tunnel> {
        Ok(Tunnel {
            id: r.get("id")?,
            name: r.get("name")?,
            owner: r.get("owner")?,
            node: r.get("node")?,
            target: r.get("target")?,
            host_header: r.get("host_header")?,
            expires_at: r.get("expires_at")?,
            created_by: r.get("created_by")?,
            created_at: r.get("created_at")?,
            closed_at: r.get("closed_at")?,
            state: r.get("state")?,
        })
    }

    /// Open, and its expiry not yet passed at `now`.
    pub fn is_open(&self, now: i64) -> bool {
        self.state == "open" && epoch_of(&self.expires_at).is_ok_and(|exp| now < exp)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub at: String,
    pub actor: String,
    pub session: Option<String>,
    pub kind: String,
    pub from_value: Option<String>,
    pub to_value: Option<String>,
    pub body: Option<String>,
}

/// What `axe tunnel add` sends.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NewTunnel {
    /// `<port>` (loopback) or `<host>:<port>`.
    pub target: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub owner: String,
    /// Seconds from now; the server's default when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_seconds: Option<i64>,
    /// `target` (default) or `preserve`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_header: Option<String>,
}

/// `<port>` is `http://127.0.0.1:<port>`; `<host>:<port>` is
/// `http://<host>:<port>` (the node decides which hosts it reaches).
pub fn parse_target(s: &str) -> Result<String> {
    let s = s.trim();
    let (host, port) = match s.rsplit_once(':') {
        Some((h, p)) => (h, p),
        None => ("127.0.0.1", s),
    };
    let port_ok = !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
        && port.parse::<u16>().is_ok_and(|p| p > 0);
    let bracketed = host.starts_with('[') && host.ends_with(']') && host.len() > 2;
    let host_ok = bracketed
        || (!host.is_empty()
            && host.len() <= 253
            && host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-')));
    if !port_ok || !host_ok {
        bail!("tunnel target {s:?}: want <port> or <host>:<port>, such as 3000 or 127.0.0.1:3000");
    }
    Ok(format!("http://{host}:{port}"))
}

/// Checks an owner: `bot:<name>` of a known bot, or `task:<N>` of a task
/// that is not done.
fn check_owner(conn: &Connection, owner: &str) -> Result<()> {
    if let Some(bot) = owner.strip_prefix("bot:") {
        crate::bot::get(conn, bot)?;
        return Ok(());
    }
    if let Some(n) = owner.strip_prefix("task:") {
        let id: i64 = n
            .parse()
            .with_context(|| format!("tunnel owner {owner:?}: task:<N> wants a task id"))?;
        let task = db::get_task(conn, id)?;
        if task.state == "done" {
            bail!("task {id} is done: its tunnels are closed");
        }
        return Ok(());
    }
    bail!("tunnel owner {owner:?}: want bot:<name> or task:<N>")
}

fn event(
    tx: &Transaction,
    actor: &Actor,
    id: &str,
    kind: &str,
    from: Option<&str>,
    to: Option<&str>,
    body: Option<&str>,
) -> Result<()> {
    tx.execute(
        "INSERT INTO tunnel_events (tunnel_id, at, actor, session, kind, from_value, to_value, body)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![id, db::now(), actor.name, actor.session, kind, from, to, body],
    )?;
    Ok(())
}

fn get_in(conn: &Connection, id: &str) -> Result<Option<Tunnel>> {
    Ok(conn
        .query_row("SELECT * FROM tunnels WHERE id=?1", [id], Tunnel::from_row)
        .optional()?)
}

/// Adds an open tunnel bound to `node`, expiring `ttl_seconds` (else
/// `default_ttl`) from `now`.
pub fn add(
    conn: &mut Connection,
    actor: &Actor,
    t: &NewTunnel,
    node: Option<&str>,
    default_ttl: i64,
    now: i64,
) -> Result<Tunnel> {
    let target = parse_target(&t.target)?;
    let ttl = t.ttl_seconds.unwrap_or(default_ttl);
    if ttl <= 0 {
        bail!("tunnel ttl must be positive");
    }
    let host_header = t.host_header.as_deref().unwrap_or("target");
    if !matches!(host_header, "target" | "preserve") {
        bail!("tunnel host_header {host_header:?}: want target or preserve");
    }
    let name = t.name.as_deref().map(str::trim).filter(|n| !n.is_empty());
    if let Some(n) = name {
        if n.len() > NAME_MAX || n.chars().any(char::is_control) {
            bail!("tunnel name: at most {NAME_MAX} characters, no control characters");
        }
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    check_owner(&tx, &t.owner)?;
    let expires = at(now.saturating_add(ttl));
    let id = loop {
        let id = new_id();
        if get_in(&tx, &id)?.is_none() {
            break id;
        }
    };
    tx.execute(
        "INSERT INTO tunnels (id, name, owner, node, target, host_header, expires_at,
         created_by, created_at, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'open')",
        params![
            id,
            name,
            t.owner,
            node,
            target,
            host_header,
            expires,
            actor.name,
            at(now)
        ],
    )?;
    event(&tx, actor, &id, "add", None, Some(&expires), Some(&target))?;
    tx.commit()?;
    get(conn, &id)
}

pub fn get(conn: &Connection, id: &str) -> Result<Tunnel> {
    get_in(conn, id)?.with_context(|| format!("tunnel {id} not found"))
}

/// The tunnel `id` if it is open at `now`.
pub fn open(conn: &Connection, id: &str, now: i64) -> Result<Option<Tunnel>> {
    if !valid_id(id) {
        return Ok(None);
    }
    Ok(get_in(conn, id)?.filter(|t| t.is_open(now)))
}

/// Open tunnels, or every tunnel with `all`; newest first.
pub fn list(conn: &Connection, all: bool) -> Result<Vec<Tunnel>> {
    let mut stmt = conn.prepare(if all {
        "SELECT * FROM tunnels ORDER BY created_at DESC, id"
    } else {
        "SELECT * FROM tunnels WHERE state='open' ORDER BY created_at DESC, id"
    })?;
    let rows = stmt.query_map([], Tunnel::from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn events(conn: &Connection, id: &str) -> Result<Vec<Event>> {
    let mut stmt = conn.prepare(
        "SELECT at, actor, session, kind, from_value, to_value, body FROM tunnel_events
         WHERE tunnel_id=?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(Event {
            at: r.get(0)?,
            actor: r.get(1)?,
            session: r.get(2)?,
            kind: r.get(3)?,
            from_value: r.get(4)?,
            to_value: r.get(5)?,
            body: r.get(6)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Sets an open tunnel to expire `ttl_seconds` from `now`.
pub fn extend(
    conn: &mut Connection,
    actor: &Actor,
    id: &str,
    ttl_seconds: i64,
    now: i64,
) -> Result<Tunnel> {
    if ttl_seconds <= 0 {
        bail!("tunnel ttl must be positive");
    }
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    expire_in(&tx, now)?;
    let t = get_in(&tx, id)?.with_context(|| format!("tunnel {id} not found"))?;
    if t.state != "open" {
        bail!("tunnel {id} is {}: add a new one", t.state);
    }
    let expires = at(now.saturating_add(ttl_seconds));
    tx.execute(
        "UPDATE tunnels SET expires_at=?1 WHERE id=?2",
        params![expires, id],
    )?;
    event(
        &tx,
        actor,
        id,
        "extend",
        Some(&t.expires_at),
        Some(&expires),
        None,
    )?;
    tx.commit()?;
    get(conn, id)
}

fn close_in(
    tx: &Transaction,
    actor: &Actor,
    t: &Tunnel,
    now: i64,
    why: Option<&str>,
) -> Result<()> {
    tx.execute(
        "UPDATE tunnels SET state='closed', closed_at=?1 WHERE id=?2",
        params![at(now), t.id],
    )?;
    event(tx, actor, &t.id, "close", Some("open"), Some("closed"), why)
}

/// Closes a tunnel now; closing a closed or expired one changes nothing.
pub fn close(conn: &mut Connection, actor: &Actor, id: &str, now: i64) -> Result<Tunnel> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    expire_in(&tx, now)?;
    let t = get_in(&tx, id)?.with_context(|| format!("tunnel {id} not found"))?;
    if t.state == "open" {
        close_in(&tx, actor, &t, now, None)?;
    }
    tx.commit()?;
    get(conn, id)
}

/// Closes every open tunnel of `owner` (`task:<N>` when the task is done),
/// inside the caller's transaction. Returns how many closed.
pub fn close_owned(tx: &Transaction, actor: &Actor, owner: &str, why: &str) -> Result<usize> {
    let open: Vec<Tunnel> = {
        let mut stmt = tx.prepare("SELECT * FROM tunnels WHERE owner=?1 AND state='open'")?;
        let rows = stmt.query_map([owner], Tunnel::from_row)?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let now = crate::remote::epoch();
    for t in &open {
        close_in(tx, actor, t, now, Some(why))?;
    }
    Ok(open.len())
}

fn expire_in(tx: &Transaction, now: i64) -> Result<usize> {
    let due: Vec<(String, String)> = {
        let mut stmt =
            tx.prepare("SELECT id, expires_at FROM tunnels WHERE state='open' AND expires_at<=?1")?;
        let rows = stmt.query_map([at(now)], |r| Ok((r.get(0)?, r.get(1)?)))?;
        rows.collect::<rusqlite::Result<_>>()?
    };
    let actor = Actor::new(EXPIRER);
    for (id, expires) in &due {
        tx.execute(
            "UPDATE tunnels SET state='expired', closed_at=?1 WHERE id=?2",
            params![expires, id],
        )?;
        event(
            tx,
            &actor,
            id,
            "expire",
            Some("open"),
            Some("expired"),
            None,
        )?;
    }
    Ok(due.len())
}

/// Marks every open tunnel whose expiry passed at `now` expired. Returns
/// how many.
pub fn expire_due(conn: &mut Connection, now: i64) -> Result<usize> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let n = expire_in(&tx, now)?;
    tx.commit()?;
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let c = db::open(&dir.path().join("t.db")).unwrap();
        (dir, c)
    }

    fn task(c: &mut Connection) -> i64 {
        db::add_task(
            c,
            &Actor::new("human"),
            &db::NewTask {
                agent: None,
                project: "p",
                title: "t",
                detail: "",
                state: "pending",
            },
        )
        .unwrap()
    }

    #[test]
    fn ids_are_hyphen_free_lowercase_alphanumerics() {
        for _ in 0..500 {
            let id = new_id();
            assert_eq!(id.len(), ID_LEN, "{id}");
            assert!(
                id.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()),
                "{id}"
            );
            assert!(valid_id(&id));
        }
        for bad in ["", "a-b", "ABC", "a.b", "a_b", &"a".repeat(33)] {
            assert!(!valid_id(bad), "{bad}");
        }
    }

    #[test]
    fn targets_default_to_loopback() {
        assert_eq!(parse_target("3000").unwrap(), "http://127.0.0.1:3000");
        assert_eq!(
            parse_target("devbox.lan:8080").unwrap(),
            "http://devbox.lan:8080"
        );
        assert_eq!(parse_target("[::1]:80").unwrap(), "http://[::1]:80");
        for bad in [
            "",
            "0",
            "70000",
            "x",
            "http://a:1",
            "a:",
            ":80",
            "a/b:1",
            "a b:1",
        ] {
            assert!(parse_target(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn add_extend_close_and_expire_with_events() {
        let (_d, mut c) = conn();
        let n = task(&mut c);
        let actor = Actor::new("bot:ops");
        let new = NewTunnel {
            target: "5173".into(),
            name: Some("vite".into()),
            owner: format!("task:{n}"),
            ..Default::default()
        };
        let t = add(&mut c, &actor, &new, Some("node-1"), DEFAULT_TTL, 1_000).unwrap();
        assert_eq!(t.state, "open");
        assert_eq!(t.target, "http://127.0.0.1:5173");
        assert_eq!(t.host_header, "target");
        assert_eq!(t.node.as_deref(), Some("node-1"));
        assert_eq!(t.created_by, "bot:ops");
        assert_eq!(epoch_of(&t.expires_at).unwrap(), 1_000 + DEFAULT_TTL);
        assert!(t.is_open(1_000) && !t.is_open(1_000 + DEFAULT_TTL));
        assert!(open(&c, &t.id, 1_001).unwrap().is_some());

        let t = extend(&mut c, &actor, &t.id, 3_600, 2_000).unwrap();
        assert_eq!(epoch_of(&t.expires_at).unwrap(), 5_600);
        assert_eq!(list(&c, false).unwrap().len(), 1);

        // Past its expiry it is no longer open, then marked expired.
        assert!(open(&c, &t.id, 5_600).unwrap().is_none());
        assert_eq!(expire_due(&mut c, 5_600).unwrap(), 1);
        assert_eq!(expire_due(&mut c, 5_601).unwrap(), 0);
        let t = get(&c, &t.id).unwrap();
        assert_eq!(t.state, "expired");
        assert!(extend(&mut c, &actor, &t.id, 60, 6_000).is_err());
        assert!(list(&c, false).unwrap().is_empty());
        assert_eq!(list(&c, true).unwrap().len(), 1);
        let kinds: Vec<_> = events(&c, &t.id)
            .unwrap()
            .into_iter()
            .map(|e| (e.kind, e.actor))
            .collect();
        assert_eq!(
            kinds,
            [
                ("add".to_string(), "bot:ops".to_string()),
                ("extend".into(), "bot:ops".into()),
                ("expire".into(), EXPIRER.into()),
            ]
        );

        let t2 = add(&mut c, &actor, &new, None, 60, 10_000).unwrap();
        let closed = close(&mut c, &Actor::new("owner"), &t2.id, 10_001).unwrap();
        assert_eq!(closed.state, "closed");
        assert!(closed.closed_at.is_some());
        assert!(open(&c, &t2.id, 10_002).unwrap().is_none());
        // Closing again changes nothing.
        close(&mut c, &Actor::new("owner"), &t2.id, 10_003).unwrap();
        assert_eq!(events(&c, &t2.id).unwrap().len(), 2);
    }

    #[test]
    fn owners_must_exist_and_tasks_not_be_done() {
        let (_d, mut c) = conn();
        let a = Actor::new("human");
        let mut new = NewTunnel {
            target: "3000".into(),
            ..Default::default()
        };
        for bad in ["", "me", "bot:nope", "task:x", "task:999"] {
            new.owner = bad.into();
            assert!(add(&mut c, &a, &new, None, 60, 0).is_err(), "{bad}");
        }
        let n = task(&mut c);
        db::set_task(
            &mut c,
            &a,
            n,
            &db::Changes {
                state: Some("done".into()),
                ..Default::default()
            },
        )
        .unwrap();
        new.owner = format!("task:{n}");
        let e = add(&mut c, &a, &new, None, 60, 0).unwrap_err();
        assert!(e.to_string().contains("done"), "{e}");
    }

    #[test]
    fn a_done_task_closes_its_tunnels() {
        let (_d, mut c) = conn();
        let a = Actor::new("human");
        let n = task(&mut c);
        let other = task(&mut c);
        let mk = |c: &mut Connection, owner: String| {
            let new = NewTunnel {
                target: "3000".into(),
                owner,
                ..Default::default()
            };
            add(c, &a, &new, None, DEFAULT_TTL, crate::remote::epoch()).unwrap()
        };
        let mine = mk(&mut c, format!("task:{n}"));
        let theirs = mk(&mut c, format!("task:{other}"));
        db::set_task(
            &mut c,
            &Actor::new("dispatcher"),
            n,
            &db::Changes {
                state: Some("done".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let mine = get(&c, &mine.id).unwrap();
        assert_eq!(mine.state, "closed");
        let ev = events(&c, &mine.id).unwrap();
        let last = ev.last().unwrap();
        assert_eq!(
            (last.kind.as_str(), last.actor.as_str()),
            ("close", "dispatcher")
        );
        assert_eq!(last.body.as_deref(), Some(&*format!("task {n} done")));
        assert_eq!(get(&c, &theirs.id).unwrap().state, "open");
    }
}
