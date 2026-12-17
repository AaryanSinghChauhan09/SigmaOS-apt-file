use std::fs;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn temp_contents_file(content: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("sigmaos_apt_file_{nanos}.contents"));
    fs::write(&path, content).expect("write temp Contents file");
    path
}

const SAMPLE_CONTENTS: &str = "\
usr/bin/sigma-sh   shells/sigma-sh
usr/bin/SIGMA-CTL  admin/sigma-ctl,utils/sigma-extra
usr/share/doc/sigma-sh/README.md shells/sigma-sh
";

#[test]
fn cli_search_ignore_case_package_only_and_json() {
    // Arrange
    let file = temp_contents_file(SAMPLE_CONTENTS);
    let bin = env!("CARGO_BIN_EXE_apt-file");

    // Act
    let out_l = Command::new(bin)
        .arg("--file")
        .arg(&file)
        .args(["-i", "-l", "--json", "search", "sigma-ctl"])
        .output()
        .expect("run cli");
    let out_show = Command::new(bin)
        .arg("--file")
        .arg(&file)
        .args(["show", "sigma-sh"])
        .output()
        .expect("run cli");
    let _ = fs::remove_file(&file);

    // Assert
    assert!(out_l.status.success());
    let s_l = String::from_utf8_lossy(&out_l.stdout);
    assert!(s_l.contains("admin/sigma-ctl"));
    assert!(s_l.contains("utils/sigma-extra"));

    assert!(out_show.status.success());
    let s_show = String::from_utf8_lossy(&out_show.stdout);
    assert!(s_show.contains("usr/bin/sigma-sh"));
}

#[test]
fn cli_rejects_unknown_option_and_missing_package() {
    // Arrange
    let file = temp_contents_file(SAMPLE_CONTENTS);
    let bin = env!("CARGO_BIN_EXE_apt-file");

    // Act
    let bad_opt = Command::new(bin)
        .arg("--file")
        .arg(&file)
        .args(["--bogus", "list"])
        .output()
        .expect("run cli");
    let missing_pkg = Command::new(bin)
        .arg("--file")
        .arg(&file)
        .args(["files", "nonexistent-pkg"])
        .output()
        .expect("run cli");
    let _ = fs::remove_file(&file);

    // Assert
    assert!(!bad_opt.status.success());
    assert!(!missing_pkg.status.success());
}
