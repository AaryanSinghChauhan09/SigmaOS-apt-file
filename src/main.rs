//! SigmaOS-apt-file — query a Debian `Contents` index.
//!
//! `apt-file [--file PATH|-] [-i|--ignore-case] [-l|--package-only] [--json] <command>`:
//!   search <needle>   paths matching a substring, with owning packages
//!   owners <path>     packages owning an exact path
//!   files|show <pkg>  paths shipped by a package
//!   list              package names in the index
//!
//! Input defaults to stdin when --file is omitted or `-`.

#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::collections::BTreeSet;
use std::io::Read;
use std::process::ExitCode;

use apt_file::ContentsIndex;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("apt-file: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str =
    "usage: apt-file [--file PATH|-] [-i|--ignore-case] [-l|--package-only] [--json] [--version] <command>\n\
         \n\
         commands:\n\
         \x20 search <needle>   search paths (substring)\n\
         \x20 owners <path>     packages owning an exact path\n\
         \x20 files <package>   paths shipped by a package (alias: show)\n\
         \x20 list              list package names";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn json_escape(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("sigmaos-apt-file {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    let mut file: Option<String> = None;
    let mut ignore_case = false;
    let mut package_only = false;
    let mut json = false;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--file" | "-f" => {
                i += 1;
                match args.get(i) {
                    Some(p) => file = Some(p.clone()),
                    None => usage(),
                }
            }
            "--ignore-case" | "-i" => ignore_case = true,
            "--package-only" | "-l" => package_only = true,
            "--json" => json = true,
            other if other.starts_with('-') => {
                return fail(format!("unknown option: {other}"));
            }
            other => rest.push(other.to_string()),
        }
        i += 1;
    }
    let (cmd, rest) = match rest.split_first() {
        Some((c, r)) => (c.as_str(), r),
        None => usage(),
    };

    let text = match file.as_deref() {
        Some(path) if path != "-" => match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) => return fail(format!("cannot read {path}: {e}")),
        },
        _ => {
            let mut buf = String::new();
            if let Err(e) = std::io::stdin().read_to_string(&mut buf) {
                return fail(format!("cannot read stdin: {e}"));
            }
            buf
        }
    };
    let index = match ContentsIndex::parse(&text) {
        Ok(i) => i,
        Err(e) => return fail(e),
    };

    match cmd {
        "search" => {
            let needle = match rest.first() {
                Some(n) => n,
                None => usage(),
            };
            let matches: Vec<(&str, Vec<&str>)> = if ignore_case {
                let lower_needle = needle.to_lowercase();
                index
                    .packages()
                    .into_iter()
                    .flat_map(|pkg| {
                        index
                            .files_of(pkg)
                            .iter()
                            .map(String::as_str)
                            .filter(|p| p.to_lowercase().contains(&lower_needle))
                            .map(move |p| (p, pkg))
                    })
                    .fold(
                        std::collections::BTreeMap::<&str, Vec<&str>>::new(),
                        |mut acc, (p, pkg)| {
                            acc.entry(p).or_default().push(pkg);
                            acc
                        },
                    )
                    .into_iter()
                    .collect()
            } else {
                index.search(needle)
            };

            if package_only {
                let pkgs: BTreeSet<&str> = matches
                    .iter()
                    .flat_map(|(_, ps)| ps.iter().copied())
                    .collect();
                if json {
                    let items: Vec<String> = pkgs.iter().map(|p| json_escape(p)).collect();
                    println!("[{}]", items.join(","));
                } else {
                    for p in pkgs {
                        println!("{p}");
                    }
                }
            } else if json {
                let items: Vec<String> = matches
                    .iter()
                    .flat_map(|(path, pkgs)| {
                        pkgs.iter().map(move |pkg| {
                            format!(
                                "{{\"path\":{},\"package\":{}}}",
                                json_escape(path),
                                json_escape(pkg)
                            )
                        })
                    })
                    .collect();
                println!("[{}]", items.join(","));
            } else {
                for (path, pkgs) in matches {
                    for pkg in pkgs {
                        println!("{path}: {pkg}");
                    }
                }
            }
        }
        "owners" => {
            let path = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            let owners = index.owners(path);
            if json {
                let items: Vec<String> = owners.iter().map(|p| json_escape(p)).collect();
                println!("[{}]", items.join(","));
            } else {
                for pkg in owners {
                    println!("{pkg}");
                }
            }
        }
        "files" | "show" => {
            let pkg = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            let key = match index.resolve_package(pkg) {
                Some(k) => k,
                None => return fail(format!("package not in index: {pkg}")),
            };
            let files = index.files_of(&key);
            if json {
                let items: Vec<String> = files.iter().map(|f| json_escape(f)).collect();
                println!("[{}]", items.join(","));
            } else {
                for p in files {
                    println!("{p}");
                }
            }
        }
        "list" => {
            let pkgs = index.packages();
            if json {
                let items: Vec<String> = pkgs.iter().map(|p| json_escape(p)).collect();
                println!("[{}]", items.join(","));
            } else {
                for p in pkgs {
                    println!("{p}");
                }
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
