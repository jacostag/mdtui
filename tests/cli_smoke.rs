use std::io::Write;
use std::process::{Command, Stdio};

fn mdtui() -> Command {
    Command::new(env!("CARGO_BIN_EXE_mdtui"))
}

#[test]
fn version_flag_prints_package_version() {
    let out = mdtui().arg("--version").output().expect("run --version");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "expected version in stdout, got: {stdout}"
    );
}

#[test]
fn help_flag_exits_zero() {
    let out = mdtui().arg("--help").output().expect("run --help");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("mdtui"));
}

#[test]
fn preview_plain_outputs_text_without_escapes() {
    let out = mdtui()
        .args([
            "--preview",
            "--color",
            "never",
            "--width",
            "80",
            "--height",
            "15",
            "README.md",
        ])
        .output()
        .expect("run --preview plain");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(!stdout.trim().is_empty());
    assert!(!stdout.contains('\x1b'));
}

#[test]
fn preview_color_emits_sgr_without_osc_queries() {
    let out = mdtui()
        .args([
            "--preview",
            "--color",
            "always",
            "--width",
            "80",
            "--height",
            "10",
            "README.md",
        ])
        .output()
        .expect("run --preview color");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("\x1b["));
    assert!(!stdout.contains("\x1b]"));
}

#[test]
fn piped_stdin_renders_without_tty() {
    let mut child = mdtui()
        .args(["--color", "never", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mdtui stdin");
    child
        .stdin
        .as_mut()
        .expect("stdin pipe")
        .write_all(b"# Hello\n\nWorld\n")
        .expect("write stdin");
    let out = child.wait_with_output().expect("wait mdtui");
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Hello"));
    assert!(stdout.contains("World"));
    assert!(!stdout.contains('\x1b'));
}
