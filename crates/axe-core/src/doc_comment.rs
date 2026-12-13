//! Doc comments: line, section and general comments on a stored doc (the
//! `/d/<path>` page), with a reply thread, kept in the server's database.
//!
//! A comment is tied to the doc version it was left on and is never deleted.
//! When a newer version is shown, each comment is relocated in it
//! ([`locate`]): a line comment's quote found again (even moved) stays
//! anchored; a quote gone while its section heading is still there attaches
//! to that section ("original text changed"); a section gone makes it stale.
//! General comments never go stale. A doc write reconciles the stored state
//! ([`reconcile`]): open comments whose anchor is gone become `stale`, and
//! a stale one whose anchor comes back is `open` again.
//!
//! Schema: two tables of their own ([`SCHEMA`]), created with
//! `CREATE TABLE IF NOT EXISTS` by [`ensure_schema`] when the server starts.
//! They are outside the numbered migrations (`db::SCHEMA_VERSION` is not
//! changed), so the database stays usable by the stock binary of the same
//! release. To drop the feature's data:
//!
//! ```sql
//! DROP TABLE IF EXISTS doc_comment_replies;
//! DROP TABLE IF EXISTS doc_comments;
//! ```

use anyhow::{bail, Context, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::db::{self, Actor};

/// The feature's tables. Additive and idempotent: safe to run at every start.
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS doc_comments (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    path        TEXT NOT NULL,
    version     TEXT NOT NULL,
    anchor_kind TEXT NOT NULL CHECK (anchor_kind IN ('line', 'section', 'general')),
    anchor      TEXT NOT NULL DEFAULT '{}',
    body        TEXT NOT NULL,
    author      TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    state       TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'resolved', 'stale')),
    updated_at  TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS doc_comments_path ON doc_comments(path, state);
CREATE TABLE IF NOT EXISTS doc_comment_replies (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    comment_id INTEGER NOT NULL REFERENCES doc_comments(id) ON DELETE CASCADE,
    kind       TEXT NOT NULL DEFAULT 'reply',
    author     TEXT NOT NULL,
    body       TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS doc_comment_replies_comment ON doc_comment_replies(comment_id);
";

/// Longest comment or reply body, in bytes.
pub const MAX_BODY: usize = 16 * 1024;
/// Longest quote kept with a line comment, in characters.
pub const MAX_QUOTE: usize = 2000;
/// Longest prefix or suffix context, in characters.
pub const MAX_CONTEXT: usize = 200;

/// Creates the feature's tables when missing ([`SCHEMA`]).
pub fn ensure_schema(conn: &Connection) -> Result<()> {
    conn.execute_batch(SCHEMA)
        .context("create the doc comment tables")
}

/// What a comment is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// A quoted span of text (a selection, or a whole line or block).
    Line,
    /// A heading and the section under it.
    Section,
    /// The whole doc.
    General,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Line => "line",
            Kind::Section => "section",
            Kind::General => "general",
        }
    }
    fn parse(s: &str) -> Result<Kind> {
        Ok(match s {
            "line" => Kind::Line,
            "section" => Kind::Section,
            "general" => Kind::General,
            _ => bail!("unknown anchor kind {s:?}: use line, section or general"),
        })
    }
}

/// A heading: its id in the rendered page and its text.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Section {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub text: String,
}

/// Where a comment points, in the version it was left on. A line comment has
/// its quote, a little context either side, the block's index in the page
/// and the section it sits in; a section comment its heading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Anchor {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suffix: Option<String>,
    /// The quoted block's index among the page's blocks (0-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
}

/// One entry of a comment's thread: a reply, or a state change with its note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reply {
    pub id: i64,
    /// `reply`, `resolve`, `reopen`, `stale` or `unstale`.
    pub kind: String,
    pub author: String,
    pub body: String,
    pub created_at: String,
}

/// How a comment sits in the version being shown ([`locate`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Found: the quote (anywhere, moved or not), the heading, or a general
    /// comment.
    Anchored,
    /// The quote is gone but its section is still there: shown on the section,
    /// marked "original text changed".
    Changed,
    /// Neither the quote nor its section is there.
    Stale,
}

/// A comment's place in a shown version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Placement {
    pub status: Status,
    /// The version it was located in.
    pub version: String,
    /// The section it sits in there, if any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<Section>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub id: i64,
    pub path: String,
    /// The doc version the comment was left on.
    pub version: String,
    pub kind: Kind,
    pub anchor: Anchor,
    pub body: String,
    pub author: String,
    pub created_at: String,
    /// `open`, `resolved` or `stale`.
    pub state: String,
    pub updated_at: String,
    pub replies: Vec<Reply>,
    /// Where it is in the version asked for (set by the server's list).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<Placement>,
    /// Where it is in the doc's latest version, when the version asked for
    /// is an older one (set by the server's list): an old version's page
    /// links each comment to its place now, or says it is outdated there.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest: Option<Placement>,
}

/// A new comment.
#[derive(Debug, Clone, Deserialize)]
pub struct New {
    pub path: String,
    pub version: String,
    pub kind: Kind,
    #[serde(default)]
    pub anchor: Anchor,
    pub body: String,
}

/// Which comments a list returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// Open and stale: everything not yet resolved.
    Unresolved,
    Open,
    Resolved,
    Stale,
    All,
}

impl Filter {
    pub fn parse(s: &str) -> Result<Filter> {
        Ok(match s {
            "" | "unresolved" => Filter::Unresolved,
            "open" => Filter::Open,
            "resolved" => Filter::Resolved,
            "stale" => Filter::Stale,
            "all" => Filter::All,
            _ => bail!("unknown state {s:?}: use open, resolved, stale, unresolved or all"),
        })
    }
    fn keeps(self, state: &str) -> bool {
        match self {
            Filter::Unresolved => state != "resolved",
            Filter::Open => state == "open",
            Filter::Resolved => state == "resolved",
            Filter::Stale => state == "stale",
            Filter::All => true,
        }
    }
}

/// A bot (`bot:<name>`) may reply and resolve but not start a comment.
pub fn is_bot(actor: &str) -> bool {
    actor.starts_with("bot:")
}

/// A refusal the server answers with 403.
pub fn forbidden(msg: impl Into<String>) -> anyhow::Error {
    db::Forbidden(msg.into()).into()
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn check_body(body: &str) -> Result<String> {
    let b = body.trim();
    if b.is_empty() {
        bail!("comment body must not be empty");
    }
    if b.len() > MAX_BODY {
        bail!("comment body is longer than {MAX_BODY} bytes");
    }
    Ok(b.to_string())
}

/// Saves a new comment by `actor` (not a bot) and returns it.
pub fn create(conn: &Connection, actor: &Actor, new: &New) -> Result<Comment> {
    if is_bot(&actor.name) {
        return Err(forbidden(
            "bots reply to and resolve doc comments; a human starts them",
        ));
    }
    let body = check_body(&new.body)?;
    if new.version.trim().is_empty() {
        bail!("version is required");
    }
    let mut anchor = new.anchor.clone();
    match new.kind {
        Kind::Line => {
            let q = anchor.quote.as_deref().map(str::trim).unwrap_or("");
            if key(q).is_empty() {
                bail!("a line comment needs the quoted text");
            }
            anchor.quote = Some(clip(q, MAX_QUOTE));
            anchor.prefix = anchor.prefix.map(|p| {
                let n = p.chars().count();
                p.chars().skip(n.saturating_sub(MAX_CONTEXT)).collect()
            });
            anchor.suffix = anchor.suffix.map(|s| clip(&s, MAX_CONTEXT));
        }
        Kind::Section => {
            let s = anchor.section.as_ref();
            if s.is_none_or(|s| s.text.trim().is_empty() && s.id.trim().is_empty()) {
                bail!("a section comment needs its heading");
            }
            anchor = Anchor {
                section: anchor.section,
                ..Anchor::default()
            };
        }
        Kind::General => anchor = Anchor::default(),
    }
    let now = db::now();
    conn.execute(
        "INSERT INTO doc_comments (path, version, anchor_kind, anchor, body, author, created_at, state, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'open', ?7)",
        params![
            new.path,
            new.version,
            new.kind.as_str(),
            serde_json::to_string(&anchor)?,
            body,
            actor.name,
            now
        ],
    )?;
    get(conn, conn.last_insert_rowid())
}

fn row_comment(r: &rusqlite::Row) -> rusqlite::Result<(Comment, String)> {
    let kind: String = r.get(3)?;
    let anchor: String = r.get(4)?;
    Ok((
        Comment {
            id: r.get(0)?,
            path: r.get(1)?,
            version: r.get(2)?,
            kind: Kind::parse(&kind).unwrap_or(Kind::General),
            anchor: serde_json::from_str(&anchor).unwrap_or_default(),
            body: r.get(5)?,
            author: r.get(6)?,
            created_at: r.get(7)?,
            state: r.get(8)?,
            updated_at: r.get(9)?,
            replies: Vec::new(),
            placement: None,
            latest: None,
        },
        kind,
    ))
}

const COLUMNS: &str =
    "id, path, version, anchor_kind, anchor, body, author, created_at, state, updated_at";

fn replies(conn: &Connection, id: i64) -> Result<Vec<Reply>> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, author, body, created_at FROM doc_comment_replies
         WHERE comment_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok(Reply {
            id: r.get(0)?,
            kind: r.get(1)?,
            author: r.get(2)?,
            body: r.get(3)?,
            created_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// One comment with its thread; "not found" (404) when there is none.
pub fn get(conn: &Connection, id: i64) -> Result<Comment> {
    let found = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM doc_comments WHERE id = ?1"),
            [id],
            row_comment,
        )
        .optional()?;
    let Some((mut c, _)) = found else {
        bail!("doc comment {id} not found");
    };
    c.replies = replies(conn, id)?;
    Ok(c)
}

/// A doc's comments (oldest first) that `filter` keeps, with their threads.
pub fn list(conn: &Connection, path: &str, filter: Filter) -> Result<Vec<Comment>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM doc_comments WHERE path = ?1 ORDER BY id"
    ))?;
    let rows: Vec<Comment> = stmt
        .query_map([path], row_comment)?
        .map(|r| r.map(|(c, _)| c))
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for mut c in rows.into_iter().filter(|c| filter.keeps(&c.state)) {
        c.replies = replies(conn, c.id)?;
        out.push(c);
    }
    Ok(out)
}

fn add_entry(conn: &Connection, id: i64, kind: &str, author: &str, body: &str) -> Result<()> {
    let now = db::now();
    conn.execute(
        "INSERT INTO doc_comment_replies (comment_id, kind, author, body, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, kind, author, body, now],
    )?;
    conn.execute(
        "UPDATE doc_comments SET updated_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    Ok(())
}

/// Adds `actor`'s reply to comment `id`'s thread. A person's reply to a
/// resolved comment opens it again (a `reopen` entry first): it is
/// something new for a bot to handle ([`needs_bot`]).
pub fn reply(conn: &Connection, actor: &Actor, id: i64, body: &str) -> Result<Comment> {
    let body = check_body(body)?;
    let c = get(conn, id)?;
    if c.state == "resolved" && !is_bot(&actor.name) {
        set_state(conn, actor, id, "open", None)?;
    }
    add_entry(conn, id, "reply", &actor.name, &body)?;
    get(conn, id)
}

/// Whether comment `c` waits for a bot: not resolved, and a person spoke
/// last in its thread. A person's comment, reply or reopen is something to
/// handle until a bot answers (replies, resolves) after it; the server's
/// own stale/unstale notes do not count either way. The "Ask bot to
/// handle" button counts these (`needsBot` in web/lib/doc-comments.ts).
pub fn needs_bot(c: &Comment) -> bool {
    if c.state == "resolved" {
        return false;
    }
    let mut person = !is_bot(&c.author);
    for r in &c.replies {
        if is_bot(&r.author) {
            person = false;
        } else if r.author != "axe" && matches!(r.kind.as_str(), "reply" | "reopen") {
            person = true;
        }
    }
    person
}

/// The entries of `c`'s thread a bot has not answered yet: those after the
/// last bot entry (all of them when no bot has written).
fn unanswered(c: &Comment) -> &[Reply] {
    let from = c
        .replies
        .iter()
        .rposition(|r| is_bot(&r.author))
        .map_or(0, |i| i + 1);
    &c.replies[from..]
}

/// Longest comment or reply text quoted in a hand-off, in characters.
const HANDOFF_TEXT: usize = 1500;

fn handoff_text(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() > HANDOFF_TEXT {
        format!("{}…", clip(&one, HANDOFF_TEXT))
    } else {
        one
    }
}

/// The wake note asking a bot to handle `pending` ([`needs_bot`]) on
/// `path`: what to run, then each comment with where it is, its quote and
/// its thread, the entries the bot has not answered yet marked `NEW`.
pub fn handoff(path: &str, pending: &[Comment]) -> String {
    let ids: Vec<String> = pending.iter().map(|c| format!("#{}", c.id)).collect();
    let mut out = format!(
        "Doc comments to handle on {path}: {n} waiting for a bot ({ids}). Read them with `axe doc comments {path}`; answer each with `axe doc comment reply <id> --body ...`, revise the doc if needed (`axe doc set`), and close each with `axe doc comment resolve <id> --note ...`.",
        n = pending.len(),
        ids = ids.join(", "),
    );
    for c in pending {
        let new = unanswered(c);
        let fresh = new.len() == c.replies.len();
        out.push_str(&format!("\n\n#{} {} comment", c.id, c.kind.as_str()));
        if let Some(s) = c.anchor.section.as_ref().filter(|s| !s.text.is_empty()) {
            out.push_str(&format!(" in \"{}\"", s.text));
        }
        out.push_str(&format!(" (left on version {})", short(&c.version)));
        if let Some(p) = &c.placement {
            match p.status {
                Status::Anchored => {}
                Status::Changed => out.push_str(", its text has changed since"),
                Status::Stale => out.push_str(", no longer in the current version"),
            }
        }
        out.push(':');
        if let Some(q) = c.anchor.quote.as_deref().filter(|q| !q.trim().is_empty()) {
            out.push_str(&format!("\n  quote: \"{}\"", handoff_text(q)));
        }
        let mark = |new: bool| if new { "NEW " } else { "" };
        out.push_str(&format!(
            "\n  {}{}: {}",
            mark(fresh && !is_bot(&c.author)),
            c.author,
            handoff_text(&c.body)
        ));
        let old = c.replies.len() - new.len();
        for (i, r) in c.replies.iter().enumerate() {
            let what = match r.kind.as_str() {
                "reply" => "replied",
                "resolve" => "resolved",
                "reopen" => "reopened",
                "stale" => "noted it stale",
                "unstale" => "noted it found again",
                k => k,
            };
            out.push_str(&format!("\n  {}{} {what}", mark(i >= old), r.author));
            if !r.body.trim().is_empty() {
                out.push_str(&format!(": {}", handoff_text(&r.body)));
            }
        }
    }
    out
}

/// Resolves comment `id` (open or stale), with an optional note in its
/// thread. Resolving a resolved comment changes nothing.
pub fn resolve(conn: &Connection, actor: &Actor, id: i64, note: Option<&str>) -> Result<Comment> {
    set_state(conn, actor, id, "resolved", note)
}

/// Opens a resolved comment again.
pub fn reopen(conn: &Connection, actor: &Actor, id: i64, note: Option<&str>) -> Result<Comment> {
    set_state(conn, actor, id, "open", note)
}

fn set_state(
    conn: &Connection,
    actor: &Actor,
    id: i64,
    to: &str,
    note: Option<&str>,
) -> Result<Comment> {
    let c = get(conn, id)?;
    let note = note.map(str::trim).filter(|n| !n.is_empty());
    if note.is_some_and(|n| n.len() > MAX_BODY) {
        bail!("note is longer than {MAX_BODY} bytes");
    }
    let changes = (to == "resolved") != (c.state == "resolved");
    if !changes {
        return Ok(c);
    }
    conn.execute(
        "UPDATE doc_comments SET state = ?2 WHERE id = ?1",
        params![id, to],
    )?;
    let kind = if to == "resolved" {
        "resolve"
    } else {
        "reopen"
    };
    add_entry(conn, id, kind, &actor.name, note.unwrap_or(""))?;
    get(conn, id)
}

/// Brings the stored open/stale state of `path`'s comments in line with
/// `doc` (the doc's current version `version`): open comments whose anchor
/// is gone become stale, stale ones found again open. Returns the ids changed.
pub fn reconcile(conn: &Connection, path: &str, version: &str, doc: &DocText) -> Result<Vec<i64>> {
    let mut changed = Vec::new();
    for c in list(conn, path, Filter::Unresolved)? {
        let stale = locate(c.kind, &c.anchor, doc).status == Status::Stale;
        let to = match (c.state.as_str(), stale) {
            ("open", true) => "stale",
            ("stale", false) => "open",
            _ => continue,
        };
        conn.execute(
            "UPDATE doc_comments SET state = ?2 WHERE id = ?1",
            params![c.id, to],
        )?;
        let (kind, note) = if stale {
            (
                "stale",
                format!("anchor not found in version {}", short(version)),
            )
        } else {
            (
                "unstale",
                format!("anchor found again in version {}", short(version)),
            )
        };
        add_entry(conn, c.id, kind, "axe", &note)?;
        changed.push(c.id);
    }
    Ok(changed)
}

fn short(v: &str) -> &str {
    &v[..v.len().min(12)]
}

// ---------------------------------------------------------------------------
// Re-anchoring

/// A doc version's text as a reader sees it, for relocating comments: the
/// text with markup removed ([`key`] form) and its headings with where each
/// starts in that text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DocText {
    pub text: String,
    pub headings: Vec<Heading>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heading {
    pub id: String,
    pub text: String,
    /// Byte offset in [`DocText::text`] where the heading starts.
    pub at: usize,
}

/// The comparable form of a piece of text, the same as the dashboard's
/// (`web/lib/doc-comments.ts` `commentKey`): inline markup characters
/// (`* _ ` ~ | # >`) dropped, whitespace runs one space, trimmed. Rendered
/// text and its source reduce to the same key.
pub fn key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for ch in s.chars() {
        if matches!(ch, '*' | '_' | '`' | '~' | '|' | '#' | '>') {
            continue;
        }
        if ch.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        out.push(ch);
    }
    out
}

/// A heading's anchor like the dashboard's (`web/lib/doc-toc.ts` `slugify`):
/// lower case, punctuation dropped, each space a `-`.
pub fn slugify(text: &str) -> String {
    let s: String = text
        .to_lowercase()
        .trim()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace() || *c == '_' || *c == '-')
        .map(|c| if c.is_whitespace() { '-' } else { c })
        .collect();
    if s.is_empty() {
        "section".into()
    } else {
        s
    }
}

/// Whether a doc renders as HTML (by its path, or by its first tag).
pub fn is_html(path: &str, content: &str) -> bool {
    let p = path.to_ascii_lowercase();
    if p.ends_with(".html") || p.ends_with(".htm") {
        return true;
    }
    let head = content
        .trim_start()
        .get(..15)
        .unwrap_or("")
        .to_ascii_lowercase();
    head.starts_with("<!doctype html") || head.starts_with("<html")
}

/// The [`DocText`] of a doc's content: HTML or markdown (anything else reads
/// as markdown, where plain text is unchanged).
pub fn doc_text(path: &str, content: &str) -> DocText {
    if is_html(path, content) {
        html_text(content)
    } else {
        markdown_text(content)
    }
}

/// Builds a [`DocText`] from (segment, is-heading) pieces.
#[derive(Default)]
struct Builder {
    doc: DocText,
    seen: std::collections::HashMap<String, usize>,
}

impl Builder {
    fn push(&mut self, s: &str) {
        let k = key(s);
        if k.is_empty() {
            return;
        }
        if !self.doc.text.is_empty() {
            self.doc.text.push(' ');
        }
        self.doc.text.push_str(&k);
    }
    fn heading(&mut self, text: &str, id: Option<String>) {
        let k = key(text);
        let id = id.unwrap_or_else(|| {
            let base = slugify(&k);
            let n = self.seen.entry(base.clone()).or_insert(0);
            let id = if *n == 0 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            *n += 1;
            id
        });
        let at = if self.doc.text.is_empty() {
            0
        } else {
            self.doc.text.len() + 1
        };
        self.push(text);
        self.doc.headings.push(Heading { id, text: k, at });
    }
}

/// Inline markdown reduced to its text: links and images to their text.
fn inline_text(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find("](") {
        let (before, after) = rest.split_at(i);
        match after[2..].find(')') {
            Some(j) => {
                out.push_str(before);
                rest = &after[2 + j + 1..];
            }
            None => {
                out.push_str(before);
                out.push_str("](");
                rest = &after[2..];
            }
        }
    }
    out.push_str(rest);
    out.replace("![", "").replace(['[', ']'], "")
}

fn markdown_text(content: &str) -> DocText {
    let mut b = Builder::default();
    let mut fence: Option<&str> = None;
    let mut lines = content.lines().peekable();
    // Frontmatter shows in the page's rail, not the body.
    if content.starts_with("---\n") || content.starts_with("---\r\n") {
        lines.next();
        for l in lines.by_ref() {
            if l.trim_end() == "---" {
                break;
            }
        }
    }
    while let Some(line) = lines.next() {
        let t = line.trim_start();
        if let Some(f) = fence {
            if t.starts_with(f) {
                fence = None;
            } else {
                b.push(line);
            }
            continue;
        }
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(&t[..3]);
            continue;
        }
        let hashes = t.chars().take_while(|c| *c == '#').count();
        if (1..=6).contains(&hashes) && t[hashes..].starts_with([' ', '\t'])
            || hashes > 0 && t.len() == hashes
        {
            let text = inline_text(t[hashes..].trim().trim_end_matches('#').trim());
            if hashes <= 6 {
                b.heading(&text, None);
            } else {
                b.push(&text);
            }
            continue;
        }
        // A setext heading: text over a line of `=` or `-`.
        if let Some(next) = lines.peek() {
            let n = next.trim();
            if !t.is_empty()
                && !n.is_empty()
                && (n.chars().all(|c| c == '=') || n.chars().all(|c| c == '-') && n.len() >= 2)
                && !t.starts_with(['-', '*', '+', '|'])
            {
                b.heading(&inline_text(t), None);
                lines.next();
                continue;
            }
        }
        // Table delimiter rows have no text.
        if t.starts_with('|') && t.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ')) {
            continue;
        }
        let body = strip_list_marker(t);
        b.push(&inline_text(body));
    }
    b.doc
}

fn strip_list_marker(t: &str) -> &str {
    for m in ["- [ ] ", "- [x] ", "* [ ] ", "* [x] ", "- ", "* ", "+ "] {
        if let Some(r) = t.strip_prefix(m) {
            return r;
        }
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        if let Some(r) = t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))
        {
            return r;
        }
    }
    t
}

/// HTML elements whose boundaries separate words.
const BLOCK_TAGS: &[&str] = &[
    "p",
    "div",
    "br",
    "li",
    "ul",
    "ol",
    "tr",
    "td",
    "th",
    "table",
    "thead",
    "tbody",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "pre",
    "blockquote",
    "hr",
    "dl",
    "dt",
    "dd",
    "figure",
    "figcaption",
    "h4",
    "h5",
    "h6",
    "body",
    "title",
    "details",
    "summary",
];

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i..];
        let end = after.find(';').filter(|e| *e <= 10);
        let Some(end) = end else {
            out.push('&');
            rest = &after[1..];
            continue;
        };
        let name = &after[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                u32::from_str_radix(&name[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &after[end + 1..];
            }
            None => {
                out.push('&');
                rest = &after[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// The value of attribute `name` in a start tag's source.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = lower[at + name.len()..].trim_start();
        if before_ok && rest.starts_with('=') {
            let off = tag.len() - rest.len() + 1;
            let v = tag[off..].trim_start();
            let (q, body) = match v.chars().next() {
                Some(q @ ('"' | '\'')) => (Some(q), &v[1..]),
                _ => (None, v),
            };
            let end = match q {
                Some(q) => body.find(q),
                None => body.find(|c: char| c.is_whitespace() || c == '>'),
            }
            .unwrap_or(body.len());
            return Some(decode_entities(&body[..end]));
        }
        from = at + name.len();
    }
    None
}

fn html_text(content: &str) -> DocText {
    let mut b = Builder::default();
    let lower = content.to_ascii_lowercase();
    let mut text = String::new();
    // The open heading: its id and collected text.
    let mut heading: Option<(Option<String>, String)> = None;
    let mut i = 0;
    let flush = |b: &mut Builder, text: &mut String| {
        b.push(&decode_entities(text));
        text.clear();
    };
    while i < content.len() {
        let Some(off) = content[i..].find('<') else {
            match &mut heading {
                Some((_, h)) => h.push_str(&content[i..]),
                None => text.push_str(&content[i..]),
            }
            break;
        };
        let chunk = &content[i..i + off];
        match &mut heading {
            Some((_, h)) => h.push_str(chunk),
            None => text.push_str(chunk),
        }
        let start = i + off;
        if lower[start..].starts_with("<!--") {
            i = lower[start..]
                .find("-->")
                .map_or(content.len(), |e| start + e + 3);
            continue;
        }
        let Some(end) = content[start..].find('>') else {
            break;
        };
        let tag = &content[start + 1..start + end];
        let tl = tag.to_ascii_lowercase();
        let closing = tl.starts_with('/');
        let name: String = tl
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        i = start + end + 1;
        if !closing && matches!(name.as_str(), "script" | "style" | "noscript" | "template") {
            i = lower[i..]
                .find(&format!("</{name}"))
                .map_or(content.len(), |e| i + e);
            continue;
        }
        if matches!(name.as_str(), "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            if closing {
                if let Some((id, h)) = heading.take() {
                    flush(&mut b, &mut text);
                    let id = id.filter(|s| !s.is_empty());
                    b.heading(&decode_entities(&h), id);
                }
            } else {
                flush(&mut b, &mut text);
                heading = Some((attr(tag, "id"), String::new()));
            }
            continue;
        }
        if BLOCK_TAGS.contains(&name.as_str()) {
            match &mut heading {
                Some((_, h)) => h.push(' '),
                None => text.push(' '),
            }
        }
    }
    if let Some((id, h)) = heading.take() {
        flush(&mut b, &mut text);
        b.heading(&decode_entities(&h), id);
    }
    flush(&mut b, &mut text);
    b.doc
}

/// The heading `s` points at in `doc`: same text first, else the same id.
fn find_section<'a>(doc: &'a DocText, s: &Section) -> Option<&'a Heading> {
    let k = key(&s.text);
    doc.headings
        .iter()
        .find(|heading| !s.id.is_empty() && heading.id == s.id && heading.text == k)
        .or_else(|| {
            doc.headings
                .iter()
                .find(|heading| !k.is_empty() && heading.text == k)
        })
        .or_else(|| {
            doc.headings
                .iter()
                .find(|h| !s.id.is_empty() && h.id == s.id)
        })
}

/// The heading a text offset sits under.
fn section_at(doc: &DocText, at: usize) -> Option<&Heading> {
    doc.headings.iter().take_while(|h| h.at <= at).last()
}

fn section_of(h: &Heading) -> Section {
    Section {
        id: h.id.clone(),
        text: h.text.clone(),
    }
}

/// Common characters at the end of `a` and the end of `b`.
fn common_suffix(a: &str, b: &str) -> usize {
    a.chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(x, y)| x == y)
        .count()
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}

/// Where `quote` best sits in `text` (byte offset), all in [`key`] form: of
/// every exact occurrence, one inside `within` (the comment's section, a
/// byte range of `text`) when there is one there, and of those the one
/// whose surroundings share the most with `prefix` and `suffix`. A value
/// repeated in several places (a table cell's) stays in its own section.
/// As the dashboard's `findQuote` (which also prefers the comment's own
/// block in the version it was left on).
pub fn find_quote(
    text: &str,
    quote: &str,
    prefix: &str,
    suffix: &str,
    within: Option<(usize, usize)>,
) -> Option<usize> {
    if quote.is_empty() {
        return None;
    }
    let mut best: Option<(usize, usize)> = None;
    let mut from = 0;
    while let Some(i) = text[from..].find(quote) {
        let at = from + i;
        let inside = within.is_some_and(|(a, b)| at >= a && at + quote.len() <= b);
        let score = usize::from(inside) * 1_000_000
            + common_suffix(text[..at].trim_end(), prefix.trim_end())
            + common_prefix(text[at + quote.len()..].trim_start(), suffix.trim_start());
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((at, score));
        }
        from = at + text[at..].chars().next().map_or(1, char::len_utf8);
    }
    best.map(|(at, _)| at)
}

/// Where a comment sits in `doc` ([`Status`]; the placement's version is left
/// empty for the caller to fill).
pub fn locate(kind: Kind, anchor: &Anchor, doc: &DocText) -> Placement {
    let place = |status, section: Option<&Heading>| Placement {
        status,
        version: String::new(),
        section: section.map(section_of),
    };
    match kind {
        Kind::General => place(Status::Anchored, None),
        Kind::Section => match anchor.section.as_ref().and_then(|s| find_section(doc, s)) {
            Some(h) => place(Status::Anchored, Some(h)),
            None => place(Status::Stale, None),
        },
        Kind::Line => {
            let quote = key(anchor.quote.as_deref().unwrap_or(""));
            let prefix = key(anchor.prefix.as_deref().unwrap_or(""));
            let suffix = key(anchor.suffix.as_deref().unwrap_or(""));
            let section = anchor.section.as_ref().and_then(|s| find_section(doc, s));
            let within = section.map(|h| {
                let end = doc
                    .headings
                    .iter()
                    .find(|n| n.at > h.at)
                    .map_or(doc.text.len(), |n| n.at);
                (h.at, end)
            });
            if let Some(at) = find_quote(&doc.text, &quote, &prefix, &suffix, within) {
                return place(Status::Anchored, section_at(doc, at));
            }
            match section {
                Some(h) => place(Status::Changed, Some(h)),
                None => place(Status::Stale, None),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conn() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.pragma_update(None, "foreign_keys", "ON").unwrap();
        ensure_schema(&c).unwrap();
        ensure_schema(&c).unwrap(); // idempotent
        c
    }

    fn line(quote: &str, section: &str) -> Anchor {
        Anchor {
            quote: Some(quote.into()),
            prefix: None,
            suffix: None,
            block: Some(1),
            section: Some(Section {
                id: slugify(section),
                text: section.into(),
            }),
        }
    }

    const V1: &str = "# Title\n\n## Plan\n\nWe ship the **first** cut on Monday.\n\nThen we test.\n\n## Risks\n\nThe `db_path` may move.\n";

    #[test]
    fn storage_round_trip() {
        let c = conn();
        let owner = Actor::new("owner");
        let new = New {
            path: "notes/a.md".into(),
            version: "v1".into(),
            kind: Kind::Line,
            anchor: line("first cut", "Plan"),
            body: "  Why Monday?  ".into(),
        };
        let made = create(&c, &owner, &new).unwrap();
        assert_eq!(made.body, "Why Monday?");
        assert_eq!(made.state, "open");
        assert_eq!(made.anchor.quote.as_deref(), Some("first cut"));
        let bot = Actor::new("bot:ops");
        assert!(create(&c, &bot, &new)
            .unwrap_err()
            .downcast_ref::<db::Forbidden>()
            .is_some());
        let r = reply(&c, &bot, made.id, "Because of the release train.").unwrap();
        assert_eq!(r.replies.len(), 1);
        assert_eq!(r.replies[0].author, "bot:ops");
        let r = resolve(&c, &bot, made.id, Some("done in v2")).unwrap();
        assert_eq!(r.state, "resolved");
        assert_eq!(r.replies[1].kind, "resolve");
        assert_eq!(r.replies[1].body, "done in v2");
        // Resolving again adds nothing.
        assert_eq!(resolve(&c, &bot, made.id, None).unwrap().replies.len(), 2);
        assert!(list(&c, "notes/a.md", Filter::Unresolved)
            .unwrap()
            .is_empty());
        assert_eq!(list(&c, "notes/a.md", Filter::All).unwrap().len(), 1);
        let r = reopen(&c, &owner, made.id, None).unwrap();
        assert_eq!(r.state, "open");
        assert_eq!(list(&c, "notes/a.md", Filter::Open).unwrap().len(), 1);
        assert!(get(&c, 999).unwrap_err().to_string().ends_with("not found"));
        // A general comment keeps no anchor; an empty body is refused.
        let g = create(
            &c,
            &owner,
            &New {
                kind: Kind::General,
                anchor: line("x", "y"),
                ..new.clone()
            },
        )
        .unwrap();
        assert_eq!(g.anchor, Anchor::default());
        assert!(create(
            &c,
            &owner,
            &New {
                body: " ".into(),
                ..new.clone()
            }
        )
        .is_err());
        assert!(create(
            &c,
            &owner,
            &New {
                anchor: Anchor::default(),
                ..new
            }
        )
        .is_err());
    }

    #[test]
    fn markdown_text_and_headings() {
        let d = doc_text("a.md", V1);
        assert!(
            d.text.contains("We ship the first cut on Monday."),
            "{}",
            d.text
        );
        assert!(d.text.contains("The dbpath may move."));
        let ids: Vec<_> = d.headings.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["title", "plan", "risks"]);
        let h = &d.headings[1];
        assert!(d.text[h.at..].starts_with("Plan"));
    }

    #[test]
    fn repeated_subheadings_keep_their_ids() {
        let anchor = Anchor {
            section: Some(Section {
                id: "plan-1".into(),
                text: "Plan".into(),
            }),
            ..Anchor::default()
        };
        for doc in [
            doc_text("a.md", "#### Plan\n\n#### Plan\n"),
            doc_text("a.html", "<h4>Plan</h4><h4>Plan</h4>"),
        ] {
            assert_eq!(locate(Kind::Section, &anchor, &doc).section, anchor.section);
        }
    }

    #[test]
    fn relocates_a_moved_quote() {
        let a = line("first cut on Monday", "Plan");
        let v2 = "# Title\n\n## Risks\n\nThe `db_path` may move.\n\n## Plan\n\nThen we test.\n\nAfter that we ship the first cut on Monday.\n";
        let p = locate(Kind::Line, &a, &doc_text("a.md", v2));
        assert_eq!(p.status, Status::Anchored);
        assert_eq!(p.section.unwrap().id, "plan");
        // Moved to another section: found there.
        let v3 = "# Title\n\n## Plan\n\nTBD.\n\n## Risks\n\nWe ship the first cut on Monday.\n";
        let p = locate(Kind::Line, &a, &doc_text("a.md", v3));
        assert_eq!(p.status, Status::Anchored);
        assert_eq!(p.section.unwrap().id, "risks");
    }

    #[test]
    fn edited_quote_falls_back_to_its_section() {
        let a = line("first cut on Monday", "Plan");
        let v2 = "# Title\n\n## Plan\n\nWe ship the first cut on Tuesday.\n";
        let p = locate(Kind::Line, &a, &doc_text("a.md", v2));
        assert_eq!(p.status, Status::Changed);
        assert_eq!(p.section.unwrap().text, "Plan");
    }

    #[test]
    fn removed_section_is_stale_and_general_never() {
        let a = line("first cut on Monday", "Plan");
        let v2 = "# Title\n\n## Risks\n\nNothing.\n";
        let d = doc_text("a.md", v2);
        assert_eq!(locate(Kind::Line, &a, &d).status, Status::Stale);
        let s = Anchor {
            section: Some(Section {
                id: "plan".into(),
                text: "Plan".into(),
            }),
            ..Anchor::default()
        };
        assert_eq!(locate(Kind::Section, &s, &d).status, Status::Stale);
        assert_eq!(
            locate(Kind::Section, &s, &doc_text("a.md", V1)).status,
            Status::Anchored
        );
        assert_eq!(
            locate(Kind::General, &Anchor::default(), &doc_text("a.md", "")).status,
            Status::Anchored
        );
    }

    #[test]
    fn context_picks_the_right_occurrence() {
        let d = doc_text(
            "a.md",
            "## A\n\nfix it now\n\n## B\n\nplease fix it today\n",
        );
        let a = Anchor {
            quote: Some("fix it".into()),
            prefix: Some("please ".into()),
            suffix: Some(" today".into()),
            ..Anchor::default()
        };
        let p = locate(Kind::Line, &a, &d);
        assert_eq!(p.section.unwrap().id, "b");
    }

    #[test]
    fn html_docs_relocate_too() {
        let v1 = r#"<!doctype html><html><head><style>h2{color:red}</style><script>var x="<h2>no</h2>"</script></head>
<body><h1>Report</h1><h2 id="goals">Goals &amp; scope</h2><p>Ship <b>the</b> catalog by Q3.</p>
<h2>Open questions</h2><ul><li>Who owns<br>imports?</li></ul></body></html>"#;
        let d = doc_text("r.html", v1);
        let ids: Vec<_> = d.headings.iter().map(|h| h.id.as_str()).collect();
        assert_eq!(ids, ["report", "goals", "open-questions"]);
        assert!(d.text.contains("Ship the catalog by Q3."), "{}", d.text);
        assert!(d.text.contains("Who owns imports?"));
        assert!(!d.text.contains("color"));
        let a = Anchor {
            quote: Some("the catalog by Q3".into()),
            section: Some(Section {
                id: "goals".into(),
                text: "Goals & scope".into(),
            }),
            ..Anchor::default()
        };
        assert_eq!(locate(Kind::Line, &a, &d).status, Status::Anchored);
        let v2 = v1.replace("Q3", "Q4");
        let p = locate(Kind::Line, &a, &doc_text("r.html", &v2));
        assert_eq!(p.status, Status::Changed);
        let v3 = v1.replace(
            r#"<h2 id="goals">Goals &amp; scope</h2><p>Ship <b>the</b> catalog by Q3.</p>"#,
            "",
        );
        assert_eq!(
            locate(Kind::Line, &a, &doc_text("r.html", &v3)).status,
            Status::Stale
        );
    }

    #[test]
    fn reconcile_marks_stale_and_back() {
        let c = conn();
        let owner = Actor::new("owner");
        let made = create(
            &c,
            &owner,
            &New {
                path: "a.md".into(),
                version: "v1".into(),
                kind: Kind::Section,
                anchor: Anchor {
                    section: Some(Section {
                        id: "plan".into(),
                        text: "Plan".into(),
                    }),
                    ..Anchor::default()
                },
                body: "tighten".into(),
            },
        )
        .unwrap();
        let gen = create(
            &c,
            &owner,
            &New {
                path: "a.md".into(),
                version: "v1".into(),
                kind: Kind::General,
                anchor: Anchor::default(),
                body: "overall".into(),
            },
        )
        .unwrap();
        let gone = doc_text("a.md", "# T\n\n## Other\n");
        assert_eq!(reconcile(&c, "a.md", "v2", &gone).unwrap(), vec![made.id]);
        assert_eq!(get(&c, made.id).unwrap().state, "stale");
        assert_eq!(get(&c, gen.id).unwrap().state, "open");
        assert_eq!(list(&c, "a.md", Filter::Unresolved).unwrap().len(), 2);
        assert_eq!(list(&c, "a.md", Filter::Stale).unwrap().len(), 1);
        let back = doc_text("a.md", V1);
        assert_eq!(reconcile(&c, "a.md", "v3", &back).unwrap(), vec![made.id]);
        let c1 = get(&c, made.id).unwrap();
        assert_eq!(c1.state, "open");
        assert_eq!(
            c1.replies
                .iter()
                .map(|r| r.kind.as_str())
                .collect::<Vec<_>>(),
            ["stale", "unstale"]
        );
    }

    #[test]
    fn replies_and_reopens_wait_for_a_bot() {
        let c = conn();
        let owner = Actor::new("owner");
        let bot = Actor::new("bot:ops");
        let made = create(
            &c,
            &owner,
            &New {
                path: "a.md".into(),
                version: "v1".into(),
                kind: Kind::Line,
                anchor: line("first cut", "Plan"),
                body: "Why Monday?".into(),
            },
        )
        .unwrap();
        // A new comment waits; the bot's answer and resolve settle it.
        assert!(needs_bot(&made));
        reply(&c, &bot, made.id, "Because of the train.").unwrap();
        assert!(!needs_bot(&get(&c, made.id).unwrap()));
        resolve(&c, &bot, made.id, Some("done")).unwrap();
        // A person's reply to the resolved thread reopens it and waits.
        let back = reply(&c, &owner, made.id, "Which train?").unwrap();
        assert_eq!(back.state, "open");
        assert_eq!(
            back.replies
                .iter()
                .map(|r| (r.kind.as_str(), r.author.as_str()))
                .collect::<Vec<_>>(),
            [
                ("reply", "bot:ops"),
                ("resolve", "bot:ops"),
                ("reopen", "owner"),
                ("reply", "owner")
            ]
        );
        assert!(needs_bot(&back));
        // A bot's reply to a resolved thread leaves it resolved.
        resolve(&c, &owner, made.id, None).unwrap();
        assert!(!needs_bot(&get(&c, made.id).unwrap()));
        let r = reply(&c, &bot, made.id, "noted").unwrap();
        assert_eq!(r.state, "resolved");
        // A reopen alone waits too; the server's notes change nothing.
        let r = reopen(&c, &owner, made.id, None).unwrap();
        assert!(needs_bot(&r));
        reply(&c, &bot, made.id, "on it").unwrap();
        add_entry(&c, made.id, "stale", "axe", "anchor not found").unwrap();
        assert!(!needs_bot(&get(&c, made.id).unwrap()));

        // The hand-off: each thread, the unanswered entries marked NEW.
        reply(&c, &owner, made.id, "Still unclear.").unwrap();
        let mut one = get(&c, made.id).unwrap();
        one.placement = Some(Placement {
            status: Status::Changed,
            version: "v2".into(),
            section: None,
        });
        let note = handoff("a.md", &[one]);
        assert!(
            note.starts_with("Doc comments to handle on a.md: 1 waiting for a bot (#1)."),
            "{note}"
        );
        assert!(note.contains("axe doc comments a.md"), "{note}");
        assert!(
            note.contains(
                "#1 line comment in \"Plan\" (left on version v1), its text has changed since:"
            ),
            "{note}"
        );
        assert!(note.contains("\n  quote: \"first cut\""), "{note}");
        assert!(note.contains("\n  owner: Why Monday?"), "{note}");
        assert!(
            note.contains("\n  bot:ops replied: Because of the train."),
            "{note}"
        );
        assert!(
            note.contains("\n  owner reopened\n  owner replied: Which train?"),
            "{note}"
        );
        // (The server's note after the bot's answer is news for it too.)
        assert!(note.contains("\n  bot:ops replied: on it\n  NEW axe noted it stale: anchor not found\n  NEW owner replied: Still unclear."), "{note}");
        assert_eq!(note.matches("NEW ").count(), 2, "{note}");
        // A comment no bot has answered: all of it is new.
        let fresh = create(
            &c,
            &owner,
            &New {
                path: "a.md".into(),
                version: "v2".into(),
                kind: Kind::General,
                anchor: Anchor::default(),
                body: "Overall fine".into(),
            },
        )
        .unwrap();
        reply(&c, &owner, fresh.id, "and one more").unwrap();
        let note = handoff("a.md", &[get(&c, fresh.id).unwrap()]);
        assert!(
            note.contains("\n  NEW owner: Overall fine\n  NEW owner replied: and one more"),
            "{note}"
        );
    }

    #[test]
    fn a_repeated_cell_value_stays_in_its_section() {
        // Like asset-db-design: "legacy_key" in a list in section 2 and in a
        // table cell in section 3.3; a cell comment saved with no context.
        let html = "<html><body><h2 id=\"arch\">2. Architecture</h2><p>genesis, asset, legacy_key, provenance</p>\
            <h3 id=\"keys\">3.3 Keys</h3><table><tr><th>Field</th><th>Rule</th></tr>\
            <tr><td>legacy_key</td><td>UNIQUE (namespace, key)</td></tr></table>\
            <h3 id=\"names\">3.4 Names</h3><p>invalid legacy_key rows</p></body></html>";
        let doc = doc_text("r.html", html);
        let cell = Anchor {
            quote: Some("legacy_key".into()),
            prefix: Some(String::new()),
            suffix: Some(String::new()),
            block: Some(7),
            section: Some(Section {
                id: "keys".into(),
                text: "3.3 Keys".into(),
            }),
        };
        let p = locate(Kind::Line, &cell, &doc);
        assert_eq!(p.status, Status::Anchored);
        assert_eq!(p.section.unwrap().id, "keys");
        // With its neighbours as context (as the page now keeps), too.
        let ctx = Anchor {
            prefix: Some("Field Rule".into()),
            suffix: Some("UNIQUE (namespace, key)".into()),
            ..cell.clone()
        };
        assert_eq!(locate(Kind::Line, &ctx, &doc).section.unwrap().id, "keys");
        // Its section gone: the best context anywhere.
        let elsewhere = Anchor {
            prefix: Some("invalid".into()),
            section: Some(Section {
                id: "gone".into(),
                text: "Gone".into(),
            }),
            ..cell.clone()
        };
        assert_eq!(
            locate(Kind::Line, &elsewhere, &doc).section.unwrap().id,
            "names"
        );
        // The section is a preference, not a limit: a quote moved out of it
        // is still found.
        let moved = Anchor {
            quote: Some("genesis, asset".into()),
            ..cell
        };
        let p = locate(Kind::Line, &moved, &doc);
        assert_eq!(
            (p.status, p.section.unwrap().id.as_str()),
            (Status::Anchored, "arch")
        );
    }

    #[test]
    fn keys_and_slugs_match_the_dashboard() {
        assert_eq!(key("  a **b**\n\t `c_d` "), "a b cd");
        assert_eq!(slugify("1. Objective & Plan"), "1-objective--plan");
        assert_eq!(slugify("!!!"), "section");
    }
}
