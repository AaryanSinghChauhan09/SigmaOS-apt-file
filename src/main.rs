//! SigmaOS-apt-file — query a Debian `Contents` index.
//!
//! `apt-file [--file PATH|-] <command>`:
//!   search <needle>   paths matching a substring, with owning packages
//!   owners <path>     packages owning an exact path
//!   files <package>   paths shipped by a package
//!   list              package names in the index
//!
//! Input defaults to stdin when --file is omitted or `-`.

use std::io::Read;
use std::process::ExitCode;

use apt_file::ContentsIndex;

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("apt-file: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: apt-file [--file PATH|-] <command>\n\
         \n\
         commands:\n\
         \x20 search <needle>   search paths (substring)\n\
         \x20 owners <path>     packages owning an exact path\n\
         \x20 files <package>   paths shipped by a package\n\
         \x20 list              list package names";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        help();
    }
    let mut file: Option<String> = None;
    let mut rest = Vec::new();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--file" {
            i += 1;
            match args.get(i) {
                Some(p) => file = Some(p.clone()),
                None => usage(),
            }
        } else {
            rest.push(args[i].clone());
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
            for (path, pkgs) in index.search(needle) {
                for pkg in pkgs {
                    println!("{path}: {pkg}");
                }
            }
        }
        "owners" => {
            let path = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            for pkg in index.owners(path) {
                println!("{pkg}");
            }
        }
        "files" => {
            let pkg = match rest.first() {
                Some(p) => p,
                None => usage(),
            };
            let key = match index.resolve_package(pkg) {
                Some(k) => k,
                None => return fail(format!("package not in index: {pkg}")),
            };
            for p in index.files_of(&key) {
                println!("{p}");
            }
        }
        "list" => {
            for p in index.packages() {
                println!("{p}");
            }
        }
        _ => usage(),
    }
    ExitCode::SUCCESS
}
