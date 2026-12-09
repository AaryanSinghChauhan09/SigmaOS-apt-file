//! SigmaOS-apt-file — Debian Contents-index file→package search.
//!
//! SigmaOS-native component's `apt-file`: searches the `Contents` index (which maps
//! every shipped file path to the package(s) containing it) so users can ask
//! "which package provides /usr/bin/foo?". Parses real `Contents-<arch>`
//! records — one per line, `<path> <section>/<package>[,<section>/<package>…]`
//! where the path may itself contain spaces and the package list is the
//! final whitespace-separated token — into an index for path lookups.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::collections::BTreeMap;

/// Errors raised by this component.
#[derive(Debug, thiserror::Error)]
pub enum ComponentError {
    /// A stanza was missing its `Package` field.
    #[error("stanza missing Package field")]
    MissingPackage,
}

/// Result alias for component operations.
pub type ComponentResult<T> = Result<T, ComponentError>;

/// One `Contents` stanza: a package and the file paths it ships.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageFiles {
    /// Source/binary package name.
    pub package: String,
    /// File paths shipped by the package (sorted, deduplicated).
    pub paths: Vec<String>,
}

/// The Contents index: package → paths, plus a path → packages reverse map.
#[derive(Debug, Default)]
pub struct ContentsIndex {
    by_package: BTreeMap<String, Vec<String>>,
    by_path: BTreeMap<String, Vec<String>>,
}

impl ContentsIndex {
    /// Empty index.
    pub fn new() -> Self {
        Self::default()
    }

    /// Parse `Contents-<arch>` text. Each record is one line:
    /// `<path><ws><section>/<package>[,<section>/<package>…]` — the
    /// package list is the final whitespace-separated token (paths may
    /// contain spaces), entries are comma-separated `section/name`
    /// pairs, and an optional `=version` suffix is stripped.
    pub fn parse(input: &str) -> ComponentResult<Self> {
        let mut idx = ContentsIndex::new();
        for raw in input.lines() {
            let line = raw.trim();
            if line.is_empty() {
                continue;
            }
            // split at the last whitespace run: left = path (may contain
            // spaces), right = comma-separated package list (never does)
            let Some((path, pkgs)) = line.rsplit_once(char::is_whitespace) else {
                continue;
            };
            let path = path.trim_end();
            if path.is_empty() {
                continue;
            }
            let mut owners = Vec::new();
            for tok in pkgs.split(',') {
                let name = tok.trim();
                // real entries are `section/package`; anything else
                // (headers, junk) is skipped
                let Some((_, pkg)) = name.split_once('/') else {
                    continue;
                };
                let pkg = pkg.split('=').next().unwrap_or(pkg).trim();
                if !pkg.is_empty() {
                    owners.push(name.split('=').next().unwrap_or(name).trim().to_string());
                }
            }
            owners.sort();
            owners.dedup();
            if owners.is_empty() {
                continue;
            }
            for pkg in &owners {
                idx.by_package
                    .entry(pkg.clone())
                    .or_default()
                    .push(path.to_string());
            }
            idx.by_path
                .entry(path.to_string())
                .or_default()
                .extend(owners);
        }
        for paths in idx.by_package.values_mut() {
            paths.sort();
            paths.dedup();
        }
        for pkgs in idx.by_path.values_mut() {
            pkgs.sort();
            pkgs.dedup();
        }
        Ok(idx)
    }

    /// All packages in the index.
    pub fn packages(&self) -> Vec<&str> {
        self.by_package.keys().map(String::as_str).collect()
    }

    /// Packages that ship exactly `path`. A leading `/` is ignored —
    /// index paths are stored without one, but users type absolute
    /// paths (`/usr/bin/foo`).
    pub fn owners(&self, path: &str) -> Vec<&str> {
        let path = path.trim_start_matches('/');
        self.by_path
            .get(path)
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default()
    }

    /// Paths shipped by `package`.
    pub fn files_of(&self, package: &str) -> &[String] {
        self.by_package
            .get(package)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Resolve a user-supplied package name to an index key: exact
    /// match first, else a unique `section/name` suffix match (index
    /// keys are section-qualified like `main/bash`, but users type
    /// `bash`).
    pub fn resolve_package(&self, name: &str) -> Option<String> {
        if self.by_package.contains_key(name) {
            return Some(name.to_string());
        }
        let suffix = format!("/{name}");
        let mut it = self.by_package.keys().filter(|k| k.ends_with(&suffix));
        match (it.next(), it.next()) {
            (Some(k), None) => Some(k.clone()),
            _ => None,
        }
    }

    /// Packages owning any path containing `needle` (case-sensitive substring).
    pub fn search(&self, needle: &str) -> Vec<(&str, Vec<&str>)> {
        let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
        for (path, pkgs) in &self.by_path {
            if path.contains(needle) {
                out.push((path.as_str(), pkgs.iter().map(String::as_str).collect()));
            }
        }
        out
    }

    /// Number of indexed packages.
    pub fn len(&self) -> usize {
        self.by_package.len()
    }

    /// Whether empty.
    pub fn is_empty(&self) -> bool {
        self.by_package.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // real Contents-amd64 records: "<path>  <section>/<pkg>[,<section>/<pkg>…]"
    const CONTENTS: &str = "bin/bash                                     shell/bash\n\
                             bin/sh                                       shell/bash,dash/dash\n\
                             usr/bin/ls                                   utils/coreutils\n\
                             usr/share/doc/coreutils/README               utils/coreutils\n\
                             usr/lib/x86_64-linux-gnu/libz.so.1           libs/zlib1g=1:1.3\n\
                             usr/share/iannix/Tools/JavaScript Library.js sound/iannix\n";

    #[test]
    fn parses_packages_and_paths() {
        let idx = ContentsIndex::parse(CONTENTS).unwrap();
        assert_eq!(idx.len(), 5);
        assert_eq!(
            idx.packages(),
            vec![
                "dash/dash",
                "libs/zlib1g",
                "shell/bash",
                "sound/iannix",
                "utils/coreutils"
            ]
        );
        // paths are stored without a leading slash, as in the index
        assert_eq!(idx.files_of("shell/bash"), &["bin/bash", "bin/sh"]);
        assert_eq!(idx.files_of("utils/coreutils").len(), 2);
    }

    #[test]
    fn owners_lookup() {
        let idx = ContentsIndex::parse(CONTENTS).unwrap();
        // comma-separated co-owners on one line; leading '/' ignored
        assert_eq!(idx.owners("/bin/sh"), vec!["dash/dash", "shell/bash"]);
        assert!(idx.owners("nonexistent").is_empty());
    }

    #[test]
    fn substring_search() {
        let idx = ContentsIndex::parse(CONTENTS).unwrap();
        let hits = idx.search("usr/bin/");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "usr/bin/ls");
        assert_eq!(hits[0].1, vec!["utils/coreutils"]);
    }

    #[test]
    fn path_with_spaces_and_version_suffix() {
        let idx = ContentsIndex::parse(CONTENTS).unwrap();
        // filename containing spaces still resolves; =version stripped
        assert_eq!(
            idx.owners("usr/share/iannix/Tools/JavaScript Library.js"),
            vec!["sound/iannix"]
        );
        assert_eq!(
            idx.owners("usr/lib/x86_64-linux-gnu/libz.so.1"),
            vec!["libs/zlib1g"]
        );
    }

    #[test]
    fn junk_lines_skipped() {
        // header-ish or malformed lines produce no records
        let idx = ContentsIndex::parse("FILE LOCATION\njust-a-path\n  \n").unwrap();
        assert!(idx.is_empty());
    }

    #[test]
    fn empty_ok() {
        assert!(ContentsIndex::parse("").unwrap().is_empty());
    }
}
