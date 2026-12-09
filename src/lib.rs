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

    /// Glob search — real `apt-file search` accepts shell-style patterns
    /// (`*`, `?`). `*` matches any sequence including `/`; `?` one char.
    /// A pattern without glob chars behaves like `search` (substring), but
    /// a leading `/` is tolerated.
    pub fn search_glob(&self, pattern: &str) -> Vec<(&str, Vec<&str>)> {
        let pat = pattern.trim().trim_start_matches('/');
        let has_glob = pat.contains('*') || pat.contains('?');
        let mut out = Vec::new();
        for (path, pkgs) in &self.by_path {
            let hit = if has_glob {
                glob_match(pat, path)
            } else {
                path.contains(pat)
            };
            if hit {
                out.push((path.as_str(), pkgs.iter().map(String::as_str).collect()));
            }
        }
        out
    }

    /// Merge another index into this one (multi-arch / multi-repo Contents
    /// files are combined by real apt-file).
    pub fn merge(&mut self, other: ContentsIndex) {
        for (pkg, paths) in other.by_package {
            self.by_package.entry(pkg).or_default().extend(paths);
        }
        for (path, pkgs) in other.by_path {
            self.by_path.entry(path).or_default().extend(pkgs);
        }
        for paths in self.by_package.values_mut() {
            paths.sort();
            paths.dedup();
        }
        for pkgs in self.by_path.values_mut() {
            pkgs.sort();
            pkgs.dedup();
        }
    }

    /// Discover and load Contents index files from a directory — real
    /// apt-file keeps them under `/var/lib/apt/lists/` as
    /// `<repo>_Contents-<arch>[.gz|.lz4|.xz]`. Plain and `.gz` are handled;
    /// other compressions are skipped.
    pub fn load_dir(dir: impl AsRef<std::path::Path>) -> ComponentResult<Self> {
        let mut idx = ContentsIndex::new();
        let dir = dir.as_ref();
        let Ok(rd) = std::fs::read_dir(dir) else {
            return Ok(idx);
        };
        let mut names: Vec<_> = rd
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("Contents-") || n.starts_with("Contents"))
            .collect();
        names.sort();
        for name in names {
            let p = dir.join(&name);
            let Ok(bytes) = std::fs::read(&p) else {
                continue;
            };
            // transparent gzip via stored magic
            let text = if bytes.starts_with(&[0x1f, 0x8b]) {
                match gunzip(&bytes) {
                    Some(t) => t,
                    None => continue,
                }
            } else {
                match String::from_utf8(bytes) {
                    Ok(t) => t,
                    Err(_) => continue,
                }
            };
            idx.merge(ContentsIndex::parse(&text)?);
        }
        Ok(idx)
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

/// Minimal glob matcher supporting `*` (any run) and `?` (one char).
/// Iterative two-pointer with backtracking on `*`.
fn glob_match(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let (mut star_p, mut star_t) = (usize::MAX, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_p = pi;
            star_t = ti;
            pi += 1;
        } else if star_p != usize::MAX {
            pi = star_p + 1;
            star_t += 1;
            ti = star_t;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// Inflate a gzip member via flate2 (real Contents files ship compressed).
fn gunzip(bytes: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut out = String::new();
    flate2::read::GzDecoder::new(bytes)
        .read_to_string(&mut out)
        .ok()
        .map(|_| out)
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

    #[test]
    fn glob_search() {
        let idx = ContentsIndex::parse(CONTENTS).unwrap();
        // wildcard across directories
        let hits = idx.search_glob("usr/bin/*");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].0, "usr/bin/ls");
        // ? single char
        assert_eq!(idx.search_glob("bin/ba??").len(), 1);
        // no glob chars → substring, leading / tolerated
        assert_eq!(idx.search_glob("/usr/share/").len(), 2);
        assert!(idx.search_glob("nonexistent-*").is_empty());
    }

    #[test]
    fn merge_combines_indexes() {
        let a = ContentsIndex::parse("bin/a  main/pkg-a\n").unwrap();
        let b = ContentsIndex::parse("bin/b  main/pkg-b\nusr/x  main/pkg-a\n").unwrap();
        let mut m = a;
        m.merge(b);
        assert_eq!(m.files_of("main/pkg-a"), &["bin/a", "usr/x"]);
        assert_eq!(m.owners("bin/b"), vec!["main/pkg-b"]);
    }

    #[test]
    fn load_dir_reads_plain_and_gz() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("aptfile-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("repoA_Contents-amd64"), "bin/x  main/pkgx\n").unwrap();
        // gzip-compressed Contents
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        enc.write_all(b"bin/y  main/pkgy\n").unwrap();
        let gz = enc.finish().unwrap();
        std::fs::write(dir.join("repoB_Contents-i386.gz"), gz).unwrap();
        // unrelated file ignored
        std::fs::write(dir.join("Packages-amd64"), "Package: nope\n").unwrap();

        let idx = ContentsIndex::load_dir(&dir).unwrap();
        assert_eq!(idx.files_of("main/pkgx"), &["bin/x"]);
        assert_eq!(idx.files_of("main/pkgy"), &["bin/y"]);
        assert_eq!(idx.len(), 2);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
