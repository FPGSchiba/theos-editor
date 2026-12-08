//! A fake process generator for tests (`theos-fake-generator <mode> describe|run ...`). It speaks
//! the generator protocol of `docs/generators.md` §3 and, per mode, breaks one rule of it. Never
//! shipped.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::Duration;

use serde_json::{Value, json};
use theos_gen_protocol::Request;

/// A valid 1x1 PNG.
const PNG: [u8; 70] = [
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63, 0x64, 0x60, 0xf8, 0x5f,
    0x0f, 0x00, 0x02, 0x87, 0x01, 0x80, 0xeb, 0x47, 0xba, 0x92, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn main() -> ExitCode {
    match real_main() {
        Ok(code) => code,
        Err(error) => {
            let _ = writeln!(io::stderr(), "theos-fake-generator: {error}");
            ExitCode::from(2)
        }
    }
}

fn real_main() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().ok_or("missing mode")?.clone();
    match args.get(1).map(String::as_str) {
        Some("describe") => describe(&mode),
        Some("run") => {
            let request = flag(&args, "--request").ok_or("missing --request")?;
            let out = flag(&args, "--out").ok_or("missing --out")?;
            run(&mode, &request, &out)
        }
        _ => Err("expected `describe` or `run` after the mode".into()),
    }
}

fn flag(args: &[String], name: &str) -> Option<PathBuf> {
    let at = args.iter().position(|a| a == name)?;
    args.get(at + 1).map(PathBuf::from)
}

fn describe(mode: &str) -> Result<ExitCode, Box<dyn std::error::Error>> {
    if mode == "slow" {
        std::thread::sleep(Duration::from_secs(60));
    }
    if mode == "bad-describe" {
        // An empty name and a duplicate recipe id: two rules broken at once.
        return emit_ok(&json!({
            "protocol": 1, "name": "", "version": "1.0.0", "produces": ["map"],
            "accepts_notes": true,
            "recipes": [
                {"id": "plain", "title": "Plain", "inputs": {}, "seeded": true},
                {"id": "plain", "title": "Again", "inputs": {}, "seeded": true}
            ]
        }));
    }
    let answer = json!({
        "protocol": 1, "name": "fake", "version": "1.0.0", "produces": ["map"],
        // `no-notes` runs as `ok` but accepts no notes.
        "accepts_notes": mode != "no-notes",
        "recipes": [
            {"id": "plain", "title": "Plain", "inputs": {}, "seeded": true},
            {"id": "knobs", "title": "Knobs", "seeded": true, "inputs": {
                "floor": {"type": "number", "default": 1, "min": 1, "max": 10, "integer": true},
                "season": {"type": "enum", "values": ["spring", "autumn"], "default": "spring"}
            }}
        ]
    });
    emit_ok(&answer)
}

fn emit_ok(value: &Value) -> Result<ExitCode, Box<dyn std::error::Error>> {
    emit(value)?;
    Ok(ExitCode::SUCCESS)
}

/// Prints one line of stdout and flushes it.
fn emit(value: &Value) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    writeln!(stdout, "{value}")?;
    stdout.flush()
}

fn progress(done: u32) -> io::Result<()> {
    emit(&json!({"event": "progress", "stage": "work", "done": done, "total": 600}))
}

fn done(manifest: &str) -> io::Result<()> {
    emit(&json!({"event": "done", "manifest": manifest}))
}

fn sleep_forever() -> ! {
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

fn run(mode: &str, request: &Path, out: &Path) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let request: Request = serde_json::from_slice(&std::fs::read(request)?)?;
    std::fs::create_dir_all(out)?;
    match mode {
        "slow" => {
            for step in 0..600 {
                progress(step)?;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
        "spawn-child" => spawn_child(&request_path_args(), out)?,
        "orphan-bad-line" => orphan_bad_line(&request_path_args(), out)?,
        "late-bad-line" => {
            // The grandchild of `orphan-bad-line`: tells the parent it is up, then the line comes
            // 300 ms later, after the parent exited.
            std::fs::write(
                out.join("ready"),
                "ready
",
            )?;
            std::thread::sleep(Duration::from_millis(300));
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "this is not json")?;
            stdout.flush()?;
            drop(stdout);
            sleep_forever();
        }
        "hold-file-bad-line" => {
            // Holds a file in --out open, then breaks the protocol and waits to be stopped.
            let _held = hold_file(out, "held.bin")?;
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "this is not json")?;
            stdout.flush()?;
            drop(stdout);
            sleep_forever();
        }
        "hold-file-child" => hold_file_child(&request_path_args(), out)?,
        "file-holder" => {
            // The grandchild of `hold-file-child`: holds a file in --out open with the inherited
            // pipes, records its process id in `<out>/holder.pid` and waits to be stopped.
            let _held = hold_file(out, "held-by-child.bin")?;
            let partial = out.join("holder.pid.part");
            std::fs::write(&partial, format!("{}\n", std::process::id()))?;
            std::fs::rename(partial, out.join("holder.pid"))?;
            sleep_forever();
        }
        "escaped-holder" => escaped_holder(&request_path_args(), out)?,
        "setsid-holder" => setsid_holder(out)?,
        "bad-json-line" => {
            let mut stdout = io::stdout().lock();
            writeln!(stdout, "this is not json")?;
            stdout.flush()?;
        }
        "missing-manifest" => done("manifest.json")?,
        "big-manifest" => {
            std::fs::write(out.join("manifest.json"), vec![b' '; 2 * 1024 * 1024])?;
            done("manifest.json")?;
        }
        "manifest-link" => {
            write_manifest(&request, out, Tweak::None)?;
            link_manifest(out)?;
            done("manifest.json")?;
        }
        "exit-nonzero" => {
            writeln!(io::stderr(), "the fake generator fails on purpose")?;
            return Ok(ExitCode::from(3));
        }
        "long-line" => {
            let mut stdout = io::stdout().lock();
            stdout.write_all(&vec![b'a'; 2 * 1024 * 1024])?;
            writeln!(stdout)?;
            stdout.flush()?;
            drop(stdout);
            sleep_forever();
        }
        "no-done" => progress(1)?,
        "double-done" => {
            write_manifest(&request, out, Tweak::None)?;
            done("manifest.json")?;
            done("manifest.json")?;
        }
        other => {
            let tweak = Tweak::of(other).ok_or_else(|| format!("unknown mode `{other}`"))?;
            progress(1)?;
            write_manifest(&request, out, tweak)?;
            done("manifest.json")?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Replaces `manifest.json` by a symbolic link to a copy of it.
#[cfg(unix)]
fn link_manifest(out: &Path) -> io::Result<()> {
    std::fs::rename(out.join("manifest.json"), out.join("real.json"))?;
    std::os::unix::fs::symlink("real.json", out.join("manifest.json"))
}

/// Symbolic links need rights on Windows; the test of this mode runs on Unix only.
#[cfg(not(unix))]
fn link_manifest(_out: &Path) -> io::Result<()> {
    Err(io::Error::other("symbolic links are not used on this OS"))
}

/// Starts a grandchild copy in `slow` mode, records both process ids in `<out>/pids.txt` and
/// sleeps.
fn spawn_child(args: &[String], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let mut command = Command::new(exe);
    command
        .arg("slow")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let child = command.spawn()?;
    let text = format!("{}\n{}\n", std::process::id(), child.id());
    std::fs::write(out.join("pids.txt"), text)?;
    sleep_forever()
}

/// Starts a grandchild that keeps stdout and stderr open, waits until it reports `<out>/ready`
/// (its start-up is outside what the test times), records its process id in `<out>/pids.txt` and
/// exits, so the grandchild's line comes after the exit of the process the client started.
fn orphan_bad_line(args: &[String], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    let child = Command::new(exe)
        .arg("late-bad-line")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !out.join("ready").exists() {
        if std::time::Instant::now() >= until {
            return Err("the grandchild did not report ready".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::fs::write(
        out.join("pids.txt"),
        format!(
            "{}
",
            child.id()
        ),
    )?;
    Ok(())
}

/// Creates `<out>/<name>` and keeps it open until the returned file is dropped. On Windows the
/// file is opened without sharing, so nothing can delete it (or its folder) while it is open.
fn hold_file(out: &Path, name: &str) -> io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(windows)]
    std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
    let mut file = options.open(out.join(name))?;
    file.write_all(b"held\n")?;
    file.flush()?;
    Ok(file)
}

/// Starts a grandchild (`file-holder`) that keeps stdout and stderr open and holds a file in
/// --out, waits until it recorded its process id, then sleeps: only a cancel or a timeout ends
/// the run.
fn hold_file_child(args: &[String], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    Command::new(exe)
        .arg("file-holder")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !out.join("holder.pid").exists() {
        if std::time::Instant::now() >= until {
            return Err("the grandchild did not record its id".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    sleep_forever()
}

/// Starts a grandchild that leaves the process tree (`setsid-holder`) and keeps stdout and
/// stderr open, waits until it recorded its process id, then sleeps: only a timeout or a cancel
/// ends the run.
fn escaped_holder(args: &[String], out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let exe = std::env::current_exe()?;
    Command::new(exe)
        .arg("setsid-holder")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !out.join("escaped.pid").exists() {
        if std::time::Instant::now() >= until {
            return Err("the grandchild did not record its id".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    sleep_forever()
}

/// The grandchild of `escaped-holder`: leaves the process group of the run in a session of its
/// own, records its process id in `<out>/escaped.pid` and holds the inherited pipes for 30 s.
fn setsid_holder(out: &Path) -> Result<(), Box<dyn std::error::Error>> {
    leave_tree()?;
    let pid = format!(
        "{}
",
        std::process::id()
    );
    let partial = out.join("escaped.pid.part");
    std::fs::write(&partial, pid)?;
    std::fs::rename(partial, out.join("escaped.pid"))?;
    std::thread::sleep(Duration::from_secs(30));
    Ok(())
}

/// Starts a session of its own, out of reach of the run's process group.
#[cfg(unix)]
fn leave_tree() -> io::Result<()> {
    nix::unistd::setsid().map(drop).map_err(io::Error::from)
}

/// The test of this mode runs on Unix only.
#[cfg(not(unix))]
fn leave_tree() -> io::Result<()> {
    Err(io::Error::other(
        "leaving the process tree is tested on Unix only",
    ))
}

/// The arguments after the mode, for a grandchild that runs the same request.
fn request_path_args() -> Vec<String> {
    std::env::args().skip(2).collect()
}

/// How a manifest differs from a correct one.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tweak {
    None,
    OutputOutside,
    BadResultKey,
    LeftoverFile,
    WrongEcho,
    BadConstraint,
}

impl Tweak {
    fn of(mode: &str) -> Option<Self> {
        Some(match mode {
            "ok" | "no-notes" => Self::None,
            "output-outside" => Self::OutputOutside,
            "bad-result-key" => Self::BadResultKey,
            "leftover-file" => Self::LeftoverFile,
            "wrong-echo" => Self::WrongEcho,
            "bad-constraint" => Self::BadConstraint,
            _ => return None,
        })
    }
}

fn write_manifest(request: &Request, out: &Path, tweak: Tweak) -> io::Result<()> {
    let seed = request.seed;
    let image = format!("s{seed}-image.png");
    let data = format!("s{seed}.json");
    std::fs::write(out.join(&image), PNG)?;
    std::fs::write(out.join(&data), format!("{{\"seed\": {seed}}}\n"))?;
    let notes: Vec<&str> = request.notes.iter().map(|n| n.id.as_str()).collect();
    let mut results = json!({"seed_echo": seed, "notes_seen": notes.join(","), "pass": true});
    if let Some(from) = &request.from {
        // The source path as the generator received it.
        results["from_seen"] = json!(from.display().to_string());
    }
    let mut outputs = json!({"image": image, "data": data});
    let mut echoed_seed = seed;
    match tweak {
        Tweak::None => {}
        Tweak::OutputOutside => outputs["image"] = json!("../outside.png"),
        Tweak::BadResultKey => results["Bad-Key"] = json!(1),
        Tweak::LeftoverFile => std::fs::write(out.join("leftover.txt"), "left over\n")?,
        Tweak::WrongEcho => echoed_seed = seed + 1,
        Tweak::BadConstraint => results["height_ok"] = json!(true),
    }
    let manifest = json!({
        "protocol": 1, "generator": "fake@1.0.0", "recipe": request.recipe, "seed": echoed_seed,
        "inputs": request.inputs, "outputs": outputs, "results": results
    });
    std::fs::write(out.join("manifest.json"), format!("{manifest}\n"))
}
