//! The scripted plugin of the supervisor's integration tests. It
//! speaks the real protocol and misbehaves on demand; every knob is
//! an environment variable (the tests set them through a wrapper
//! script, so parallel tests do not share an environment):
//!
//! - `FAKE_LOG=<file>`: append `pid <n>` at start and `recv <line>`
//!   for every line read from stdin (plus `shutdown` before a clean
//!   exit on the shutdown message)
//! - `FAKE_STDERR=<text>`: print it to stderr at start
//! - `FAKE_PRELUDE=<lines>`: print these stdout lines before `ready`
//! - `FAKE_READY=0`: never answer `hello`
//! - `FAKE_PROTOCOL=<n>`: the protocol number `ready` carries
//! - `FAKE_SEND=<lines>`: print these stdout lines right after `ready`
//! - `FAKE_FLOOD=1`: then print 2 MiB without a newline, then `\n`
//! - `FAKE_SEND_AFTER_FLOOD=<lines>`: and these lines after that
//! - `FAKE_EXIT_AFTER_MS=<n>`: exit with status 1 after n ms
//! - `FAKE_NO_READ=1`: never read stdin (a plugin that hangs)
//! - `FAKE_IGNORE_SHUTDOWN=1`: stay alive through `shutdown` and EOF
//! - `FAKE_IGNORE_TERM=1`: as above, and SIGTERM does nothing (the
//!   process re-executes itself under `sh` with TERM trapped to
//!   empty; an ignored signal survives exec)
//!
//! Multi-line values hold one stdout line each.

use mestro_ipc::plugin::{HostMessage, PROTOCOL};
use std::io::{BufRead as _, Write as _};
use std::os::unix::process::CommandExt as _;
use std::time::Duration;

fn var(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn flag(name: &str) -> bool {
    var(name).as_deref() == Some("1")
}

fn log(line: &str) {
    let Some(path) = var("FAKE_LOG") else { return };
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

fn say(line: &str) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn say_all(lines: &str) {
    for line in lines.lines() {
        say(line);
    }
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(3600));
    }
}

fn main() {
    if flag("FAKE_IGNORE_TERM") && var("FAKE_TERM_IGNORED").is_none() {
        let error = match std::env::current_exe() {
            Ok(exe) => std::process::Command::new("sh")
                .arg("-c")
                .arg("trap '' TERM; exec \"$0\"")
                .arg(exe)
                .env("FAKE_TERM_IGNORED", "1")
                .exec(),
            Err(e) => e,
        };
        eprintln!("cannot ignore SIGTERM: {error}");
        std::process::exit(2);
    }
    let ignore_shutdown = flag("FAKE_IGNORE_SHUTDOWN") || flag("FAKE_IGNORE_TERM");

    log(&format!("pid {}", std::process::id()));
    if let Some(text) = var("FAKE_STDERR") {
        eprintln!("{text}");
    }
    if let Some(ms) = var("FAKE_EXIT_AFTER_MS").and_then(|ms| ms.parse().ok()) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            std::process::exit(1);
        });
    }

    let mut stdin = std::io::stdin().lock();
    if !flag("FAKE_NO_READ") {
        let mut hello = String::new();
        let _ = stdin.read_line(&mut hello);
        log(&format!("recv {}", hello.trim_end()));
    }

    if let Some(lines) = var("FAKE_PRELUDE") {
        say_all(&lines);
    }
    if var("FAKE_READY").as_deref() != Some("0") {
        let protocol = var("FAKE_PROTOCOL")
            .and_then(|n| n.parse().ok())
            .unwrap_or(PROTOCOL);
        say(&format!(r#"{{"type":"ready","protocol":{protocol}}}"#));
    }
    if let Some(lines) = var("FAKE_SEND") {
        say_all(&lines);
    }
    if flag("FAKE_FLOOD") {
        let chunk = vec![b'a'; 64 * 1024];
        let mut out = std::io::stdout().lock();
        for _ in 0..32 {
            let _ = out.write_all(&chunk);
        }
        let _ = out.write_all(b"\n");
        let _ = out.flush();
        drop(out);
        if let Some(lines) = var("FAKE_SEND_AFTER_FLOOD") {
            say_all(&lines);
        }
    }

    if flag("FAKE_NO_READ") {
        sleep_forever();
    }
    for line in stdin.lines() {
        let Ok(line) = line else { break };
        log(&format!("recv {line}"));
        if !ignore_shutdown && HostMessage::parse_line(&line) == Ok(HostMessage::Shutdown) {
            log("shutdown");
            std::process::exit(0);
        }
    }
    if ignore_shutdown {
        sleep_forever();
    }
}
