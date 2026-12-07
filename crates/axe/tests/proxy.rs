//! Outbound HTTP through a forward proxy from the environment
//! (`axe_core::proxy`): the blob store's bucket requests go through
//! `HTTP_PROXY`; its bearer token source on a `NO_PROXY` host and the CLI's
//! calls to the axe server stay direct; `HTTPS_PROXY` targets are reached
//! with `CONNECT`.

mod common;

use common::*;
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

type Log = Arc<Mutex<Vec<String>>>;
/// (request line, lower-case headers, body).
type Request = (String, HashMap<String, String>, Vec<u8>);

/// One HTTP/1.1 request.
fn read_request(stream: &TcpStream) -> Option<Request> {
    let mut r = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    if r.read_line(&mut line).ok()? == 0 {
        return None;
    }
    let mut headers = HashMap::new();
    loop {
        let mut h = String::new();
        r.read_line(&mut h).ok()?;
        let h = h.trim_end();
        if h.is_empty() {
            break;
        }
        let (k, v) = h.split_once(':')?;
        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
    }
    let len = headers
        .get("content-length")
        .and_then(|l| l.parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; len];
    r.read_exact(&mut body).ok()?;
    Some((line.trim_end().to_string(), headers, body))
}

/// Serves each connection on its own thread with `handle`.
fn serve(handle: impl Fn(TcpStream) + Send + Sync + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let handle = Arc::new(handle);
    std::thread::spawn(move || {
        for s in listener.incoming().flatten() {
            let h = Arc::clone(&handle);
            std::thread::spawn(move || h(s));
        }
    });
    addr
}

fn reply(mut s: &TcpStream, status: u16, headers: &str, body: &[u8]) {
    let _ = write!(
        s,
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(body);
}

/// A path-style S3 bucket keeping objects in memory; logs request lines.
fn mock_s3() -> (String, Log) {
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    // Path -> (content type, bytes).
    type Objects = Mutex<HashMap<String, (String, Vec<u8>)>>;
    let objects: Arc<Objects> = Arc::default();
    let addr = serve(move |s| {
        let Some((line, headers, body)) = read_request(&s) else {
            return;
        };
        seen.lock().unwrap().push(line.clone());
        let mut parts = line.split(' ');
        let (method, target) = (parts.next().unwrap(), parts.next().unwrap());
        // Absolute form (from a proxy) or origin form.
        let path = match target.split_once("://") {
            Some((_, rest)) => &rest[rest.find('/').unwrap_or(rest.len())..],
            None => target,
        };
        let path = path.split('?').next().unwrap().to_string();
        if headers.get("authorization").map(String::as_str) != Some("Bearer tok") {
            return reply(&s, 401, "", b"");
        }
        let mut objects = objects.lock().unwrap();
        match (method, objects.get(&path)) {
            ("PUT", _) => {
                let ct = headers.get("content-type").cloned().unwrap_or_default();
                objects.insert(path, (ct, body));
                reply(&s, 200, "", b"");
            }
            ("HEAD", Some((ct, b))) => {
                let _ = write!(
                    &s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nContent-Type: {ct}\r\nConnection: close\r\n\r\n",
                    b.len()
                );
            }
            ("GET", Some((ct, b))) => reply(&s, 200, &format!("Content-Type: {ct}\r\n"), b),
            _ => reply(&s, 404, "", b""),
        }
    });
    (addr, log)
}

/// A token source like the GKE metadata server; logs request lines.
fn mock_token() -> (String, Log) {
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    let addr = serve(move |s| {
        let Some((line, _, _)) = read_request(&s) else {
            return;
        };
        seen.lock().unwrap().push(line);
        reply(&s, 200, "", br#"{"access_token":"tok","expires_in":3600}"#);
    });
    (addr, log)
}

/// A forward proxy: logs each request line (and `CONNECT`), refuses
/// `CONNECT`, and sends every other request to `upstream` whatever its host.
fn proxy_stub(upstream: String) -> (String, Log) {
    let log: Log = Arc::default();
    let seen = Arc::clone(&log);
    let addr = serve(move |s| {
        let Some((line, headers, body)) = read_request(&s) else {
            return;
        };
        seen.lock().unwrap().push(line.clone());
        if line.starts_with("CONNECT ") {
            return reply(&s, 403, "", b"");
        }
        let mut up = TcpStream::connect(&upstream).unwrap();
        let mut head = format!("{line}\r\n");
        for (k, v) in &headers {
            head.push_str(&format!("{k}: {v}\r\n"));
        }
        head.push_str("\r\n");
        up.write_all(head.as_bytes()).unwrap();
        up.write_all(&body).unwrap();
        let mut back = Vec::new();
        let _ = up.read_to_end(&mut back);
        let _ = (&s).write_all(&back);
    });
    (format!("http://{addr}"), log)
}

#[test]
fn outbound_calls_use_the_proxy_except_no_proxy_hosts_and_the_axe_server() {
    let (s3, s3_log) = mock_s3();
    let (token, token_log) = mock_token();
    let (proxy, proxy_log) = proxy_stub(s3);

    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("config.toml");
    // The bucket host does not resolve: only the proxy can reach it.
    std::fs::write(
        &config,
        format!(
            "[blobs.s3]\nendpoint = \"http://bucket.proxied.invalid:9000\"\nbucket = \"b\"\n\
             path_style = true\nbearer_token_url = \"http://{token}/token\"\n"
        ),
    )
    .unwrap();
    let srv = Server::start_with(
        dir.path(),
        &config,
        Some(TOKEN),
        &[],
        &[
            ("HTTP_PROXY", proxy.as_str()),
            ("NO_PROXY", "localhost, 127.0.0.1,metadata.google.internal"),
        ],
    );

    // The CLI with every proxy variable set and no NO_PROXY still talks
    // to the server directly.
    let file = dir.path().join("a.txt");
    std::fs::write(&file, b"through the egress proxy").unwrap();
    let cli = |args: &[&str]| {
        let out = srv
            .cli(args)
            .env("HTTP_PROXY", &proxy)
            .env("HTTPS_PROXY", &proxy)
            .env("ALL_PROXY", &proxy)
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let added: serde_json::Value =
        serde_json::from_str(&cli(&["blob", "add", file.to_str().unwrap(), "--json"])).unwrap();
    let sha = added["sha256"].as_str().unwrap().to_string();
    let out = dir.path().join("a.out");
    cli(&["blob", "show", &sha, "-o", out.to_str().unwrap()]);
    assert_eq!(std::fs::read(&out).unwrap(), b"through the egress proxy");

    // Every bucket request went through the proxy, in absolute form.
    let via_proxy = proxy_log.lock().unwrap().clone();
    let bucket = s3_log.lock().unwrap().clone();
    assert!(!bucket.is_empty());
    assert_eq!(via_proxy, bucket, "the bucket saw only proxied requests");
    for line in &via_proxy {
        assert!(
            line.contains(&format!(
                " http://bucket.proxied.invalid:9000/b/sha256/{sha} "
            )),
            "{line}"
        );
    }
    let methods: Vec<&str> = via_proxy
        .iter()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert_eq!(methods, ["HEAD", "PUT", "GET"], "{via_proxy:?}");
    // The token (a NO_PROXY host) was fetched directly, in origin form.
    assert_eq!(*token_log.lock().unwrap(), ["GET /token HTTP/1.1"]);
    drop(srv);

    // An https:// target goes through HTTPS_PROXY with CONNECT (the stub
    // refuses it, so the check fails, but only after asking the proxy).
    let (proxy, connect_log) = proxy_stub("127.0.0.1:1".into());
    let home = tempfile::tempdir().unwrap();
    let o = std::process::Command::new(BIN)
        .args(["upgrade", "--check"])
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", home.path().join(".cache"))
        .env("AXE_CONFIG", home.path().join("config.toml"))
        .env("AXE_RELEASE_API", "https://api.proxied.invalid/repos/o/r")
        .env("HTTPS_PROXY", &proxy)
        .env("NO_PROXY", "localhost")
        .env_remove("AXE_TASK")
        .env_remove("AXE_BOT")
        .output()
        .unwrap();
    assert!(!o.status.success(), "{o:?}");
    assert_eq!(
        *connect_log.lock().unwrap(),
        ["CONNECT api.proxied.invalid:443 HTTP/1.1"],
        "{o:?}"
    );
}
