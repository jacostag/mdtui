use std::io::Write;
use std::process::{Command, Stdio};

fn mdtui() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mdtui"));
    cmd.env(
        "XDG_CONFIG_HOME",
        std::env::temp_dir().join("mdtui-smoke-no-config"),
    )
    .env_remove("KITTY_WINDOW_ID")
    .env_remove("TERM_PROGRAM");
    cmd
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

#[cfg(unix)]
#[test]
fn interactive_tui_renders_handles_keys_and_exits_cleanly() {
    let script = r#"
import fcntl, os, pty, select, struct, subprocess, sys, termios, time

bin_path, doc_path = sys.argv[1], sys.argv[2]
try:
    master, slave = pty.openpty()
except OSError as exc:
    print(f"SKIP: no pty ({exc})")
    sys.exit(0)

fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 100, 0, 0))
env = os.environ.copy()
env["TERM"] = "xterm-256color"
env["XDG_CONFIG_HOME"] = os.path.join(os.environ.get("TMPDIR", "/tmp"), "mdtui-smoke-no-config")
env.pop("KITTY_WINDOW_ID", None)
env.pop("TERM_PROGRAM", None)

proc = subprocess.Popen(
    [bin_path, doc_path],
    stdin=slave,
    stdout=slave,
    stderr=slave,
    env=env,
    close_fds=True,
)
os.close(slave)

buf = bytearray()
deadline = time.time() + 10.0
replied_dsr = False
sent_keys = False
while time.time() < deadline:
    r, _, _ = select.select([master], [], [], 0.1)
    if r:
        try:
            chunk = os.read(master, 65536)
        except OSError:
            break
        if not chunk:
            break
        buf.extend(chunk)
        if b"\x1b[6n" in chunk:
            os.write(master, b"\x1b[1;1R")
            replied_dsr = True
    if replied_dsr and not sent_keys and len(buf) > 1000:
        time.sleep(0.15)
        os.write(master, b"jjk")
        time.sleep(0.15)
        os.write(master, b"?")
        time.sleep(0.25)
        os.write(master, b"\x1b")
        time.sleep(0.15)
        os.write(master, b"q")
        sent_keys = True
    if proc.poll() is not None:
        break

if proc.poll() is None:
    os.write(master, b"q")
    try:
        proc.wait(timeout=3)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()
os.close(master)

tail = bytes(buf[-500:]).decode("utf-8", errors="replace")
assert sent_keys, f"never sent keys (replied_dsr={replied_dsr}, bytes={len(buf)}, tail={tail!r})"
assert proc.returncode == 0, f"exit={proc.returncode}, tail={tail!r}"
assert b"\x1b[?1049h" in buf, f"missing alt screen enter, tail={tail!r}"
assert b"\x1b[?1049l" in buf, f"missing alt screen leave, tail={tail!r}"
assert b"README.md" in buf, f"missing README.md in output, tail={tail!r}"
assert b"Mdtui Shortcuts" in buf, f"missing Help overlay in output, tail={tail!r}"
"#;

    let out = match Command::new("python3")
        .args(["-c", script, env!("CARGO_BIN_EXE_mdtui"), "README.md"])
        .output()
    {
        Ok(out) => out,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return,
        Err(err) => panic!("failed to run python3 PTY harness: {err}"),
    };
    assert!(
        out.status.success(),
        "interactive PTY test failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}
