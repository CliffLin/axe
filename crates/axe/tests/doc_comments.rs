//! Doc comments: `/api/docs/comments` (list, create, reply, resolve, reopen,
//! ask a bot), re-anchoring across doc versions, and the `axe doc comments`
//! / `axe doc comment` CLI.
mod common;

use axe::bot::{self, NewBot};
use axe::db::{self, Actor};
use common::{Server, TOKEN};
use serde_json::{json, Value};

/// (status, body) of an authorized API write.
fn post(srv: &Server, path: &str, body: Value) -> (u16, Value) {
    let key = match body["actor"].as_str() {
        Some(bot) if bot.starts_with("bot:") => common::key_for(&srv.db, bot),
        _ => TOKEN.to_string(),
    };
    match ureq::post(&format!("{}{path}", srv.url))
        .set("Authorization", &format!("Bearer {key}"))
        .send_json(body)
    {
        Ok(r) => (r.status(), r.into_json().unwrap()),
        Err(ureq::Error::Status(c, r)) => (c, r.into_json().unwrap()),
        Err(e) => panic!("POST {path}: {e}"),
    }
}

/// Writes `content` at `path` as `actor`; returns the new version.
fn write(srv: &Server, path: &str, content: &str, actor: &str) -> String {
    let (s, v) = post(
        srv,
        "/api/docs",
        json!({"path": path, "content": content, "actor": actor}),
    );
    assert!(s == 201 || s == 200, "{v}");
    v["version"].as_str().unwrap().to_string()
}

fn comments(srv: &Server, path: &str, extra: &str) -> Value {
    srv.get(&format!("/api/docs/comments?path={path}{extra}"))
}

fn by_id(list: &Value, id: &Value) -> Value {
    list["comments"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| &c["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no comment {id} in {list}"))
}

const V1: &str = "# Rollout\n\n## Plan\n\nWe ship the **first** cut on Monday.\n\nThen we test it.\n\n## Risks\n\nThe `db_path` may move.\n";

#[test]
fn comments_follow_the_doc_across_versions() {
    let dir = tempfile::tempdir().unwrap();
    let srv = Server::start(dir.path());
    let p = "notes/rollout.md";
    let v1 = write(&srv, p, V1, "bot:ops");

    // A line, a section and a general comment on v1.
    let (s, line) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "Why Monday?",
               "anchor": {"quote": "first cut on Monday", "prefix": "We ship the ", "suffix": ".",
                          "block": 1, "section": {"id": "plan", "text": "Plan"}}}),
    );
    assert_eq!(s, 201, "{line}");
    assert_eq!(line["version"], v1.as_str());
    assert_eq!(line["author"], "human");
    assert_eq!(line["placement"]["status"], "anchored");
    let (_, edited) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "Test what?",
               "anchor": {"quote": "Then we test it.", "section": {"id": "plan", "text": "Plan"}}}),
    );
    let (_, risks) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "section", "body": "More risks?",
               "anchor": {"section": {"id": "risks", "text": "Risks"}}}),
    );
    let (_, general) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "general", "body": "Add a diagram."}),
    );
    // Bots reply and resolve but do not start comments; bad input is refused.
    let (s, e) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "general", "body": "hi", "actor": "bot:ops"}),
    );
    assert_eq!(s, 403, "{e}");
    let (s, _) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "x", "anchor": {}}),
    );
    assert_eq!(s, 400);
    let (s, _) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": "notes/missing.md", "kind": "general", "body": "x"}),
    );
    assert_eq!(s, 404);

    // v2: the quote moves to Risks, "Then we test it." is edited, Risks
    // survives; then v3 drops Risks entirely.
    let v2 = write(
        &srv,
        p,
        "# Rollout\n\n## Plan\n\nThen we test it twice.\n\n## Risks\n\nThe `db_path` may move. We ship the first cut on Monday.\n",
        "bot:ops",
    );
    let l = comments(&srv, p, "");
    assert_eq!(l["version"], v2.as_str());
    let c = by_id(&l, &line["id"]);
    assert_eq!(c["placement"]["status"], "anchored");
    assert_eq!(c["placement"]["section"]["id"], "risks");
    assert_eq!(c["version"], v1.as_str(), "stays tied to its version");
    let c = by_id(&l, &edited["id"]);
    assert_eq!(c["placement"]["status"], "changed");
    assert_eq!(c["placement"]["section"]["text"], "Plan");
    assert_eq!(c["state"], "open");
    assert_eq!(by_id(&l, &risks["id"])["placement"]["status"], "anchored");

    write(
        &srv,
        p,
        "# Rollout\n\n## Plan\n\nThen we test it twice.\n",
        "human",
    );
    let l = comments(&srv, p, "");
    let c = by_id(&l, &risks["id"]);
    assert_eq!(c["placement"]["status"], "stale");
    assert_eq!(c["state"], "stale", "the write marked it stale");
    assert_eq!(c["replies"][0]["kind"], "stale");
    // Its quote went with Risks, but its own section (Plan) is still there.
    let c = by_id(&l, &line["id"]);
    assert_eq!(
        (c["state"].as_str(), c["placement"]["status"].as_str()),
        (Some("open"), Some("changed"))
    );
    let g = by_id(&l, &general["id"]);
    assert_eq!(
        (g["state"].as_str(), g["placement"]["status"].as_str()),
        (Some("open"), Some("anchored"))
    );
    // Placed in the version it was left on, it is found again.
    let old = comments(&srv, p, &format!("&version={v1}"));
    assert_eq!(by_id(&old, &risks["id"])["placement"]["status"], "anchored");

    // The CLI: open (open and stale) by default, with context to act on.
    let out = srv.ok(&["doc", "comments", p]);
    assert!(out.starts_with("4 comments on notes/rollout.md"), "{out}");
    assert!(out.contains("quote:   \"first cut on Monday\""), "{out}");
    assert!(out.contains("context: …We ship the [[quote]] .…"), "{out}");
    assert!(
        out.contains("original text changed; attached to section \"Plan\" (#plan)"),
        "{out}"
    );
    assert!(
        out.contains("stale: its anchor is gone in version"),
        "{out}"
    );
    assert!(
        out.contains(&format!("axe doc show {p} --version {v1}")),
        "{out}"
    );
    assert!(out.contains("general: the whole doc"), "{out}");
    let j: Value = serde_json::from_str(&srv.ok(&["doc", "comments", p, "--json"])).unwrap();
    assert_eq!(j["comments"].as_array().unwrap().len(), 4);

    // A bot replies (from a file) and resolves with a note.
    let id = risks["id"].to_string();
    let f = dir.path().join("reply.txt");
    std::fs::write(&f, "Risks moved to the runbook.\n").unwrap();
    let out = srv
        .cli_as(
            "bot:ops",
            &[
                "doc",
                "comment",
                "reply",
                &id,
                "--file",
                f.to_str().unwrap(),
            ],
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let out = String::from_utf8(out.stdout).unwrap();
    assert!(out.contains("bot:ops replied"), "{out}");
    assert!(out.contains("Risks moved to the runbook."), "{out}");
    let out = srv
        .cli_as(
            "bot:ops",
            &[
                "doc",
                "comment",
                "resolve",
                &id,
                "--note",
                "see runbook",
                "--json",
            ],
        )
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let c: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(c["state"], "resolved");
    assert_eq!(
        c["replies"].as_array().unwrap().last().unwrap()["body"],
        "see runbook"
    );
    assert!(srv.ok(&["doc", "comments", p]).starts_with("3 comments"));
    assert!(srv
        .ok(&["doc", "comments", p, "--state", "resolved"])
        .starts_with("1 comment "));
    assert!(srv
        .ok(&["doc", "comments", p, "--state", "all"])
        .starts_with("4 comments"));
    let reopened = srv.ok(&["doc", "comment", "reopen", &id]);
    assert!(reopened.contains(&format!("#{id}  open")), "{reopened}");
    assert!(srv
        .ok(&["doc", "comment", "show", &id])
        .contains("reopened"));
    let bad = srv.run(&["doc", "comments", p, "--state", "nope"]);
    assert!(!bad.status.success());
    let bad = srv.run(&["doc", "comment", "reply", "999", "--body", "x"]);
    assert!(!bad.status.success());
}

#[test]
fn html_docs_reanchor_by_heading_and_quote() {
    let dir = tempfile::tempdir().unwrap();
    let srv = Server::start(dir.path());
    let p = "reports/r.html";
    let html = "<!doctype html><html><body><h1>Report</h1><h2 id=\"goals\">Goals</h2><p>Ship <b>the</b> catalog by Q3.</p><h2>Open questions</h2><p>Who owns imports?</p></body></html>";
    write(&srv, p, html, "human");
    let (_, c) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "Q3 is tight",
               "anchor": {"quote": "the catalog by Q3", "section": {"id": "goals", "text": "Goals"}}}),
    );
    let (_, s) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "section", "body": "answer these",
               "anchor": {"section": {"id": "open-questions", "text": "Open questions"}}}),
    );
    write(&srv, p, &html.replace("Q3", "Q4"), "human");
    let l = comments(&srv, p, "");
    assert_eq!(by_id(&l, &c["id"])["placement"]["status"], "changed");
    assert_eq!(by_id(&l, &s["id"])["placement"]["status"], "anchored");
    write(
        &srv,
        p,
        &html.replace("<h2>Open questions</h2><p>Who owns imports?</p>", ""),
        "human",
    );
    let l = comments(&srv, p, "");
    assert_eq!(by_id(&l, &c["id"])["placement"]["status"], "anchored");
    assert_eq!(by_id(&l, &s["id"])["state"], "stale");
}

#[test]
fn ask_wakes_the_bot_that_last_wrote_the_doc() {
    let dir = tempfile::tempdir().unwrap();
    let srv = Server::start(dir.path());
    {
        let mut conn = db::open(&srv.db).unwrap();
        for name in ["writer", "other"] {
            let b = NewBot {
                name: name.into(),
                agent: Some("fake".into()),
                identity: String::new(),
                conduct: String::new(),
                notes: String::new(),
                heartbeat: None,
                nudge_after: None,
                labels: vec!["a".into()],
            };
            bot::create(&mut conn, &Actor::new("human"), &b, 1_800_000_000).unwrap();
        }
    }
    let p = "notes/ask.md";
    write(&srv, p, "# A\n\n## B\n\ntext\n", "bot:writer");
    let (s, e) = post(&srv, "/api/docs/comments/ask", json!({"path": p}));
    assert_eq!(s, 400, "no open comments: {e}");
    let (_, c1) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "general", "body": "one"}),
    );
    let (_, c2) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "general", "body": "two"}),
    );
    assert_eq!(comments(&srv, p, "")["can_ask"], true);
    let wake_count = || {
        db::open(&srv.db)
            .unwrap()
            .query_row("SELECT count(*) FROM bot_wakes", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap()
    };
    let before = wake_count();
    let (status, denied) = post(
        &srv,
        "/api/docs/comments/ask",
        json!({"path":p,"actor":"bot:writer"}),
    );
    assert_eq!(status, 403, "{denied}");
    let session = ureq::post(&format!("{}/api/session", srv.url))
        .set("Authorization", &format!("Bearer {TOKEN}"))
        .call()
        .unwrap();
    let cookie = session
        .header("set-cookie")
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let portal = |origin: &str| {
        ureq::post(&format!("{}/api/docs/comments/ask", srv.url))
            .set("Cookie", cookie)
            .set("Origin", origin)
            .send_json(json!({"path":p}))
    };
    assert!(matches!(
        portal("https://other.invalid"),
        Err(ureq::Error::Status(401, _))
    ));
    assert_eq!(wake_count(), before);
    assert_eq!(portal(&srv.url).unwrap().status(), 201);
    assert_eq!(wake_count(), before + 1);
    let (s, w) = post(&srv, "/api/docs/comments/ask", json!({"path": p}));
    assert_eq!(s, 201, "{w}");
    assert_eq!(w["bot"], "writer");
    assert_eq!(w["comments"], json!([c1["id"], c2["id"]]));
    let note = w["note"].as_str().unwrap();
    assert!(
        note.contains(p) && note.contains(&format!("#{}", c1["id"])),
        "{note}"
    );
    let conn = db::open(&srv.db).unwrap();
    let wakes = bot::wakes(&conn, "writer", true, 100).unwrap();
    assert!(
        wakes
            .iter()
            .any(|x| x.body.contains("axe doc comments notes/ask.md")),
        "{wakes:?}"
    );
    // The bot answers and resolves #1 and answers #2: nothing waits.
    for (id, verb, text) in [
        (&c1["id"], "reply", "Done."),
        (&c1["id"], "resolve", "fixed"),
        (&c2["id"], "reply", "Which part?"),
    ] {
        let (s, v) = post(
            &srv,
            &format!("/api/docs/comments/{id}/{verb}"),
            json!({"body": text, "note": text, "actor": "bot:writer"}),
        );
        assert_eq!(s, 200, "{v}");
    }
    let (s, e) = post(&srv, "/api/docs/comments/ask", json!({"path": p}));
    assert_eq!(s, 400, "{e}");
    assert!(
        e["error"].as_str().unwrap().contains("waiting for a bot"),
        "{e}"
    );
    // A person's reply on each: the resolved one opens again, and both go
    // to the bot with their threads, the new replies marked.
    let (_, r1) = post(
        &srv,
        &format!("/api/docs/comments/{}/reply", c1["id"]),
        json!({"body": "Not quite: the table too."}),
    );
    assert_eq!(r1["state"], "open", "{r1}");
    post(
        &srv,
        &format!("/api/docs/comments/{}/reply", c2["id"]),
        json!({"body": "The second half."}),
    );
    let (s, w) = post(&srv, "/api/docs/comments/ask", json!({"path": p}));
    assert_eq!(s, 201, "{w}");
    assert_eq!(w["comments"], json!([c1["id"], c2["id"]]));
    let note = w["note"].as_str().unwrap();
    for want in [
        "\n  human: one",
        "\n  bot:writer replied: Done.\n  bot:writer resolved: fixed\n  NEW human reopened\n  NEW human replied: Not quite: the table too.",
        "\n  bot:writer replied: Which part?\n  NEW human replied: The second half.",
    ] {
        assert!(note.contains(want), "{want:?} in {note}");
    }
    // An explicit pick, and a doc a person wrote last needs one.
    let (s, w) = post(
        &srv,
        "/api/docs/comments/ask",
        json!({"path": p, "bot": "bot:other"}),
    );
    assert_eq!((s, w["bot"].as_str()), (201, Some("other")));
    write(&srv, p, "# A\n\n## B\n\ntext 2\n", "human");
    let (s, e) = post(&srv, "/api/docs/comments/ask", json!({"path": p}));
    assert_eq!(s, 400);
    assert!(
        e["error"].as_str().unwrap_or("").contains("pick the bot"),
        "{e}"
    );
}

#[test]
fn an_old_version_lists_where_each_comment_is_now() {
    let dir = tempfile::tempdir().unwrap();
    let srv = Server::start(dir.path());
    let p = "notes/old.md";
    let v1 = write(&srv, p, V1, "bot:ops");
    let (_, kept) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "Why Monday?",
               "anchor": {"quote": "first cut on Monday", "section": {"id": "plan", "text": "Plan"}}}),
    );
    let (_, gone) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "line", "body": "Which db?",
               "anchor": {"quote": "may move", "section": {"id": "risks", "text": "Risks"}}}),
    );
    let (_, done) = post(
        &srv,
        "/api/docs/comments",
        json!({"path": p, "kind": "general", "body": "ok"}),
    );
    post(
        &srv,
        &format!("/api/docs/comments/{}/resolve", done["id"]),
        json!({}),
    );
    let v2 = write(
        &srv,
        p,
        "# Rollout\n\nA new intro.\n\n## Plan\n\nWe ship the **first** cut on Monday.\n",
        "bot:ops",
    );
    // The latest version: the v1 comments placed in it, no `latest`.
    let now = comments(&srv, p, &format!("&state=all&version={v2}"));
    assert!(now["latest"].is_null(), "{now}");
    assert_eq!(by_id(&now, &kept["id"])["placement"]["status"], "anchored");
    assert_eq!(by_id(&now, &gone["id"])["placement"]["status"], "stale");
    assert_eq!(by_id(&now, &gone["id"])["version"], v1.as_str());
    assert!(by_id(&now, &kept["id"]).get("latest").is_none());
    // Resolved stays resolved across versions.
    assert_eq!(by_id(&now, &done["id"])["state"], "resolved");
    // The v1 page: placed in v1, and where each is in the latest.
    let old = comments(&srv, p, &format!("&state=all&version={v1}"));
    assert_eq!(old["version"], v1.as_str());
    assert_eq!(old["latest"], v2.as_str());
    let k = by_id(&old, &kept["id"]);
    assert_eq!(k["placement"]["status"], "anchored");
    assert_eq!(k["latest"]["status"], "anchored");
    assert_eq!(k["latest"]["version"], v2.as_str());
    let g = by_id(&old, &gone["id"]);
    assert_eq!(g["placement"]["status"], "anchored");
    assert_eq!(g["latest"]["status"], "stale");
    assert_eq!(by_id(&old, &done["id"])["state"], "resolved");
}
