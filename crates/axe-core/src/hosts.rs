//! The server's host model (`[server] domain`, `host_sep`, `scheme`): the
//! portal answers on the domain `D`, signed blob links on `b{sep}D`,
//! tunnels on `t-<id>{sep}D` (`tunnel.rs`), and any other `Host` is
//! unknown. `host_sep` `"."` gives `b.axe.example`;
//! `"-"` gives `b-<name>.example.com`, one label under the parent, so one
//! wildcard certificate covers every host.

use anyhow::{bail, Result};

/// What a request's `Host` header names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostKind {
    /// The domain itself, or a loopback address (the node or CLI on the
    /// same machine or pod).
    Portal,
    /// `b{sep}D`: signed blob links only.
    Blob,
    /// `t-<id>{sep}D`: the tunnel `id` (`[a-z0-9]`, no `-`, so
    /// `t-<id>-<uid>` splits one way). The server answers it only when
    /// tunnels are enabled.
    Tunnel(String),
    /// Anything else, including no `Host`.
    Unknown,
}

/// The host model of a server with `[server] domain` set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hosts {
    domain: String,
    sep: char,
    https: bool,
}

impl Hosts {
    /// Checks and builds the model from the `[server]` keys.
    pub fn new(domain: &str, host_sep: Option<&str>, scheme: Option<&str>) -> Result<Hosts> {
        let sep = match host_sep.unwrap_or(".") {
            "." => '.',
            "-" => '-',
            other => bail!("server.host_sep {other:?}: want \".\" or \"-\""),
        };
        let https = match scheme.unwrap_or("http") {
            "http" => false,
            "https" => true,
            other => bail!("server.scheme {other:?}: want \"http\" or \"https\""),
        };
        let label_ok = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        };
        if domain.len() > 253 || !domain.split('.').all(label_ok) {
            bail!(
                "server.domain {domain:?}: want a lowercase host name such as \"axe.example\" \
                 (no scheme, port or path)"
            );
        }
        let hosts = Hosts {
            domain: domain.to_string(),
            sep,
            https,
        };
        if sep == '-' && !label_ok(hosts.blob_host().split('.').next().unwrap_or("")) {
            bail!("server.domain {domain:?}: b-{domain} is not a valid host name");
        }
        Ok(hosts)
    }

    /// Whether the portal is served over HTTPS (its cookie is then
    /// `__Host-` and `Secure`).
    pub fn https(&self) -> bool {
        self.https
    }

    pub fn scheme(&self) -> &'static str {
        if self.https {
            "https"
        } else {
            "http"
        }
    }

    /// The blob host, `b{sep}D`.
    pub fn blob_host(&self) -> String {
        format!("b{}{}", self.sep, self.domain)
    }

    /// The portal's base URL, `{scheme}://D` (`[blobs] public_url`).
    pub fn portal_url(&self) -> String {
        format!("{}://{}", self.scheme(), self.domain)
    }

    /// The blob site's base URL, `{scheme}://b{sep}D` (`[blobs] link_url`).
    pub fn blob_url(&self) -> String {
        format!("{}://{}", self.scheme(), self.blob_host())
    }

    /// A tunnel's host, `t-<id>{sep}D`.
    pub fn tunnel_host(&self, id: &str) -> String {
        format!("t-{id}{}{}", self.sep, self.domain)
    }

    /// A tunnel's base URL, `{scheme}://t-<id>{sep}D`.
    pub fn tunnel_url(&self, id: &str) -> String {
        format!("{}://{}", self.scheme(), self.tunnel_host(id))
    }

    /// Classifies a request's `Host` header (any case, any port).
    pub fn classify(&self, host: Option<&str>) -> HostKind {
        let Some(name) = host.map(host_name) else {
            return HostKind::Unknown;
        };
        if name == self.domain || is_loopback(&name) {
            HostKind::Portal
        } else if name == self.blob_host() {
            HostKind::Blob
        } else if let Some(id) = name
            .strip_suffix(self.domain.as_str())
            .and_then(|n| n.strip_suffix(self.sep))
            .and_then(|n| n.strip_prefix("t-"))
            .filter(|id| crate::tunnel::valid_id(id))
        {
            HostKind::Tunnel(id.to_string())
        } else {
            HostKind::Unknown
        }
    }
}

/// The lowercased name of a `Host` header without its port; an IPv6
/// literal keeps no brackets.
fn host_name(host: &str) -> String {
    let host = host.trim().to_ascii_lowercase();
    if let Some(rest) = host.strip_prefix('[') {
        return rest.split(']').next().unwrap_or("").to_string();
    }
    match host.rsplit_once(':') {
        Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name.to_string(),
        _ => host,
    }
}

fn is_loopback(name: &str) -> bool {
    matches!(name, "127.0.0.1" | "::1" | "localhost")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_separator_classifies_lan_hosts() {
        let h = Hosts::new("axe.hlab", None, None).unwrap();
        assert_eq!(h.portal_url(), "http://axe.hlab");
        assert_eq!(h.blob_url(), "http://b.axe.hlab");
        assert_eq!(h.tunnel_url("k3x9q2"), "http://t-k3x9q2.axe.hlab");
        for (host, kind) in [
            ("axe.hlab", HostKind::Portal),
            ("AXE.hlab:80", HostKind::Portal),
            ("axe.hlab:8790", HostKind::Portal),
            ("b.axe.hlab", HostKind::Blob),
            ("B.Axe.Hlab:80", HostKind::Blob),
            ("nope.axe.hlab", HostKind::Unknown),
            ("t-k3x9q2.axe.hlab", HostKind::Tunnel("k3x9q2".into())),
            ("T-K3X9Q2.axe.hlab:80", HostKind::Tunnel("k3x9q2".into())),
            ("t-.axe.hlab", HostKind::Unknown),
            ("t-a-b.axe.hlab", HostKind::Unknown),
            ("t-a_b.axe.hlab", HostKind::Unknown),
            ("t-ab.c.axe.hlab", HostKind::Unknown),
            ("t-ab-axe.hlab", HostKind::Unknown),
            ("t-ab.xaxe.hlab", HostKind::Unknown),
            ("b-axe.hlab", HostKind::Unknown),
            ("xaxe.hlab", HostKind::Unknown),
            ("10.42.0.7:8790", HostKind::Unknown),
            ("127.0.0.1:8790", HostKind::Portal),
            ("localhost", HostKind::Portal),
            ("[::1]:8790", HostKind::Portal),
            ("[::1]", HostKind::Portal),
        ] {
            assert_eq!(h.classify(Some(host)), kind, "{host}");
        }
        assert_eq!(h.classify(None), HostKind::Unknown);
    }

    #[test]
    fn dash_separator_flattens_to_one_label() {
        let h = Hosts::new("u1.axe.example", Some("-"), Some("https")).unwrap();
        assert!(h.https());
        assert_eq!(h.portal_url(), "https://u1.axe.example");
        assert_eq!(h.blob_url(), "https://b-u1.axe.example");
        assert_eq!(h.tunnel_url("k3x9q2"), "https://t-k3x9q2-u1.axe.example");
        for (host, kind) in [
            ("u1.axe.example", HostKind::Portal),
            ("u1.axe.example:443", HostKind::Portal),
            ("b-u1.axe.example", HostKind::Blob),
            ("b.u1.axe.example", HostKind::Unknown),
            ("u2.axe.example", HostKind::Unknown),
            ("b-u2.axe.example", HostKind::Unknown),
            ("t-x-u1.axe.example", HostKind::Tunnel("x".into())),
            (
                "t-k3x9q2-u1.axe.example:443",
                HostKind::Tunnel("k3x9q2".into()),
            ),
            ("t-k3x9q2.u1.axe.example", HostKind::Unknown),
            ("t-k3x9q2-u2.axe.example", HostKind::Unknown),
            ("t-a-b-u1.axe.example", HostKind::Unknown),
            ("t--u1.axe.example", HostKind::Unknown),
            ("127.0.0.1", HostKind::Portal),
        ] {
            assert_eq!(h.classify(Some(host)), kind, "{host}");
        }
    }

    #[test]
    fn rejects_bad_settings() {
        for (domain, sep, scheme) in [
            ("", None, None),
            ("http://axe.hlab", None, None),
            ("axe.hlab:8790", None, None),
            ("axe.hlab/x", None, None),
            ("Axe.hlab", None, None),
            ("axe..hlab", None, None),
            ("-axe.hlab", None, None),
            ("axe.hlab", Some("_"), None),
            ("axe.hlab", Some(""), None),
            ("axe.hlab", None, Some("ftp")),
            ("axe.hlab", None, Some("HTTPS")),
        ] {
            assert!(
                Hosts::new(domain, sep, scheme).is_err(),
                "{domain} {sep:?} {scheme:?}"
            );
        }
        let long = "a".repeat(62);
        assert!(Hosts::new(&format!("{long}.x"), Some("."), None).is_ok());
        // b-<62 chars> is 64 octets, over one DNS label.
        assert!(Hosts::new(&format!("{long}.x"), Some("-"), None).is_err());
    }
}
