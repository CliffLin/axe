//! Embeds `skills/axe` (`axe skill install`, `skill.rs`): it writes
//! `$OUT_DIR/skill_files.rs`, the skill's files as `(relative path, bytes)`.
//! A build outside this repository (a crates.io package) has no
//! `skills/axe` and embeds none. The version string is axe-core's
//! (`crates/axe-core/build.rs`, `axe_core::version`).
use std::path::{Path, PathBuf};

fn main() {
    embed_skill();
}

/// Writes `skill_files.rs`: `SKILL_FILES`, every file under `skills/axe`
/// sorted by its `/`-separated relative path.
fn embed_skill() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest.join("../../skills/axe");
    let mut files = Vec::new();
    if root.is_dir() {
        println!("cargo:rerun-if-changed={}", root.display());
        walk(&root, &root, &mut files);
    }
    files.sort();
    let mut out = String::from("pub static SKILL_FILES: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in files {
        out.push_str(&format!("    ({rel:?}, include_bytes!({abs:?})),\n"));
    }
    out.push_str("];\n");
    let dest = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("skill_files.rs");
    std::fs::write(dest, out).unwrap();
}

fn walk(root: &Path, dir: &Path, files: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            walk(root, &path, files);
        } else if path.is_file() {
            let rel = path.strip_prefix(root).unwrap();
            let rel: Vec<_> = rel.iter().map(|c| c.to_string_lossy()).collect();
            let abs = path.canonicalize().unwrap();
            files.push((rel.join("/"), abs.to_string_lossy().into_owned()));
        }
    }
}
