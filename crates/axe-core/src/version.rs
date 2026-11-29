//! The build this binary is: the crate version and the commit `build.rs`
//! found, as `axe --version`, `GET /api/version` and node reports show it.

use serde::Deserialize;

/// What `axe --version` prints: the crate version, plus the short commit
/// when the build knew it (`build.rs`).
pub const VERSION: &str = env!("AXE_VERSION");

/// The running server's build (`GET /api/version`), which the dashboard shows.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(rename = "ServerVersion"))]
pub struct Version {
    /// What `axe --version` prints: the crate version, plus the short commit
    /// when the build knew it (`build.rs`).
    pub version: String,
    /// The whole commit the binary was built from, when known.
    pub commit: Option<String>,
}

pub fn version() -> Version {
    let commit = env!("AXE_COMMIT");
    Version {
        version: VERSION.to_string(),
        commit: (!commit.is_empty()).then(|| commit.to_string()),
    }
}
