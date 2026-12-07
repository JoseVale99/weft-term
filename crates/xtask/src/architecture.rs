//! Dependency rules between the workspace crates.
//!
//! The rules are the architecture in executable form: the terminal engine is
//! UI-free, the configuration and storage layers know nothing about the window,
//! and only the binary glue (`weft`) may put them together.

use std::path::Path;

/// External crates each workspace crate may depend on.
const ALLOWED: [(&str, &[&str]); 6] = [
    (
        "weft-term",
        &["serde", "serde_json", "unicode-segmentation"],
    ),
    ("weft-config", &["serde", "thiserror", "toml"]),
    ("weft-store", &["redb"]),
    ("weft-agent", &[]),
    (
        "weft",
        &[
            "copypasta",
            "glyphon",
            "pollster",
            "rustls",
            "webpki-roots",
            "wgpu",
            "winit",
            "weft-agent",
            "weft-config",
            "weft-store",
            "weft-term",
        ],
    ),
    ("xtask", &["weft-term"]),
];

/// Returns every dependency that breaks the rules, formatted for the test.
pub fn violations(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for (krate, allowed) in ALLOWED {
        let manifest = root.join("crates").join(krate).join("Cargo.toml");
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            out.push(format!("{krate}: missing {}", manifest.display()));
            continue;
        };
        for name in dependencies(&text) {
            if !allowed.contains(&name.as_str()) {
                out.push(format!("{krate} must not depend on {name}"));
            }
        }
    }
    out
}

/// Dependency names in the `[dependencies]` table of one manifest.
///
/// A hand-written key scan is enough here: the manifests are ours, small and
/// checked in, and the test does not need a full TOML parser for four lines.
pub fn dependencies(manifest: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut inside = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[dependencies]";
            continue;
        }
        if !inside || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, _)) = line.split_once('=') else {
            // Continuation of a multi-line dependency value.
            continue;
        };
        let name = key
            .split('.')
            .next()
            .unwrap_or_default()
            .trim()
            .trim_matches('"');
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            continue;
        }
        if !name.is_empty() {
            names.push(name.to_owned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_workspace_obeys_the_dependency_rules() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let violations = violations(&root);
        assert!(violations.is_empty(), "{violations:#?}");
    }

    #[test]
    fn dependencies_are_read_from_the_right_table() {
        let manifest = "[package]\nname = \"demo\"\n[dependencies]\nserde = \"1\"\nfoo.workspace = true\n\n[dev-dependencies]\nproptest = \"1\"\n";
        assert_eq!(dependencies(manifest), ["serde", "foo"]);
    }
}
