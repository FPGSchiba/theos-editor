//! The stdio client against the fake process generator.

// Everything here is test code, so the lints that allow panics in tests apply to the helpers too.
#![cfg(test)]

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Map, json};
use sysinfo::{Pid, ProcessesToUpdate, System};
use theos_gen_protocol::process::{self, Cancel, Options, Outcome, Sinks};
use theos_gen_protocol::rules::Violation;
use theos_gen_protocol::{Description, Event, Manifest, Note, PROTOCOL, Request};

fn command(mode: &str) -> Vec<OsString> {
    vec![
        theos_gen_protocol::fake_generator_path().into_os_string(),
        OsString::from(mode),
    ]
}

fn request(seed: u64, notes: Vec<Note>) -> Request {
    Request {
        protocol: PROTOCOL,
        recipe: "plain".to_owned(),
        seed,
        inputs: Map::new(),
        from: None,
        notes,
    }
}

fn describe_ok() -> Description {
    match process::describe(&command("ok"), &Options::default(), &Cancel::new()) {
        Outcome::Ok(description) => description,
        other => panic!("describe: {other:?}"),
    }
}

/// Builds the fake generator (once per test process) and describes it, so that a test that times a
/// run or starts a deadline does not count the build.
fn warm_up() {
    describe_ok();
}

fn run_mode(
    mode: &str,
    request: &Request,
    out: &Path,
    opts: &Options,
    cancel: &Cancel,
) -> (Outcome<Manifest>, Vec<Event>) {
    let mut events = Vec::new();
    let mut on_event = |event: &Event| events.push(event.clone());
    let mut on_log = |_: &str| {};
    let outcome = process::run(
        &command(mode),
        &describe_ok(),
        request,
        out,
        opts,
        cancel,
        &mut Sinks {
            on_event: &mut on_event,
            on_log: &mut on_log,
        },
    );
    (outcome, events)
}

fn run_default(mode: &str, request: &Request, out: &Path) -> Outcome<Manifest> {
    run_mode(mode, request, out, &Options::default(), &Cancel::new()).0
}

fn violation_rule(outcome: &Outcome<Manifest>) -> &'static str {
    match outcome {
        Outcome::Violation(Violation { rule, .. }) => rule,
        other => panic!("expected a violation, got {other:?}"),
    }
}

// AC: CE-29.7
#[test]
fn ok_describes_and_runs() {
    let description = describe_ok();
    assert_eq!(description.name, "fake");
    assert_eq!(description.recipes.len(), 2);
    let out = tempfile::tempdir().unwrap();
    let (outcome, events) = run_mode(
        "ok",
        &request(3, vec![]),
        out.path(),
        &Options::default(),
        &Cancel::new(),
    );
    let Outcome::Ok(manifest) = outcome else {
        panic!("expected Ok, got {outcome:?}");
    };
    assert_eq!(manifest.results["seed_echo"], json!(3));
    for path in manifest.outputs.values() {
        assert!(out.path().join(path).is_file(), "{path}");
    }
    assert!(matches!(events.last(), Some(Event::Done { .. })));
}

#[test]
fn notes_reach_the_generator() {
    let note = |id: &str| Note {
        id: id.to_owned(),
        about: "x".to_owned(),
        text: "t".to_owned(),
    };
    let out = tempfile::tempdir().unwrap();
    let Outcome::Ok(manifest) =
        run_default("ok", &request(1, vec![note("n1"), note("n3")]), out.path())
    else {
        panic!("run failed");
    };
    assert_eq!(manifest.results["notes_seen"], json!("n1,n3"));
}

fn gone(pid: u32) -> bool {
    let mut system = System::new().unwrap();
    let pid = Pid::from_u32(pid);
    system.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
    system.process(pid).is_none()
}

fn read_pids(file: &Path) -> Option<Vec<u32>> {
    let text = std::fs::read_to_string(file).ok()?;
    let pids: Vec<u32> = text.lines().filter_map(|l| l.trim().parse().ok()).collect();
    (pids.len() == 2 && text.ends_with('\n')).then_some(pids)
}

// AC: CE-29.3
#[test]
fn cancel_stops_the_whole_tree() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let cancel = Cancel::new();
    let watcher = {
        let cancel = cancel.clone();
        let file: PathBuf = out.path().join("pids.txt");
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until {
                if let Some(pids) = read_pids(&file) {
                    let alive = pids.iter().all(|p| !gone(*p));
                    cancel.cancel();
                    return Some((pids, alive));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            cancel.cancel();
            None
        })
    };
    let started = Instant::now();
    let (outcome, _) = run_mode(
        "spawn-child",
        &request(1, vec![]),
        out.path(),
        &Options::default(),
        &cancel,
    );
    let (pids, alive) = watcher.join().unwrap().expect("both pids were written");
    assert!(alive, "both processes must run before the cancel");
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(25));
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && !pids.iter().all(|p| gone(*p)) {
        std::thread::sleep(Duration::from_millis(50));
    }
    for pid in pids {
        assert!(gone(pid), "process {pid} still runs");
    }
}

#[test]
fn cancel_returns_within_five_seconds() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let cancel = Cancel::new();
    let later = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        later.cancel();
    });
    let started = Instant::now();
    let (outcome, _) = run_mode(
        "slow",
        &request(1, vec![]),
        out.path(),
        &Options::default(),
        &cancel,
    );
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_timeout_stops_the_tree() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let opts = Options {
        timeout: Some(Duration::from_millis(300)),
        cwd: None,
    };
    let started = Instant::now();
    let (outcome, _) = run_mode(
        "slow",
        &request(1, vec![]),
        out.path(),
        &opts,
        &Cancel::new(),
    );
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_line_over_a_mebibyte_is_a_violation() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let started = Instant::now();
    let outcome = run_default("long-line", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.line");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn exit_zero_without_done_is_a_violation() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("no-done", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.no-done");
}

#[test]
fn a_bad_json_line_is_a_violation() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("bad-json-line", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.json");
}

#[test]
fn exit_nonzero_is_failed() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("exit-nonzero", &request(1, vec![]), out.path());
    let Outcome::Failed { message, exit } = outcome else {
        panic!("expected Failed, got {outcome:?}");
    };
    assert_eq!(exit, Some(3));
    assert!(message.contains("on purpose"), "{message}");
}

#[test]
fn a_second_done_is_a_violation() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("double-done", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.done-twice");
}

#[test]
fn a_missing_manifest_is_a_violation() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("missing-manifest", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.manifest");
}

#[test]
fn manifest_and_folder_rules_apply_to_what_the_generator_wrote() {
    for (mode, rule) in [
        ("output-outside", "manifest.output-path"),
        ("bad-result-key", "manifest.result-key"),
        ("leftover-file", "out-dir.leftover"),
        ("wrong-echo", "manifest.echo"),
        ("bad-constraint", "manifest.constraint"),
    ] {
        let out = tempfile::tempdir().unwrap();
        let outcome = run_default(mode, &request(1, vec![]), out.path());
        assert_eq!(violation_rule(&outcome), rule, "{mode}");
    }
}

#[test]
fn cancel_during_describe_is_cancelled() {
    warm_up();
    let cancel = Cancel::new();
    let later = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        later.cancel();
    });
    let started = Instant::now();
    let outcome = process::describe(&command("slow"), &Options::default(), &cancel);
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_command_that_cannot_start_is_failed() {
    let outcome = process::describe(
        &[OsString::from("theos-no-such-generator-binary")],
        &Options::default(),
        &Cancel::new(),
    );
    assert!(
        matches!(outcome, Outcome::Failed { exit: None, .. }),
        "{outcome:?}"
    );
}

#[test]
fn a_violation_after_the_exit_stops_a_descendant_that_holds_the_pipes() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let file = out.path().join("pids.txt");
    let watcher = std::thread::spawn(move || {
        let until = Instant::now() + Duration::from_secs(20);
        while Instant::now() < until {
            let pid = std::fs::read_to_string(&file)
                .ok()
                // The line break shows that the whole id was written.
                .filter(|text| text.ends_with('\n'))
                .and_then(|text| text.trim().parse::<u32>().ok());
            if let Some(pid) = pid {
                return Some((pid, !gone(pid)));
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        None
    });
    let started = Instant::now();
    let outcome = run_default("orphan-bad-line", &request(1, vec![]), out.path());
    let elapsed = started.elapsed();
    let (pid, was_alive) = watcher.join().unwrap().expect("the pid was written");
    assert_eq!(violation_rule(&outcome), "process.json");
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    // The line comes 300 ms after the exit, so the run must have waited for it.
    assert!(elapsed >= Duration::from_millis(250), "{elapsed:?}");
    assert!(
        was_alive,
        "the descendant must run while the generator exits"
    );
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until && !gone(pid) {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(gone(pid), "process {pid} still runs");
}

#[test]
fn a_panicking_handler_stops_the_tree_and_the_panic_propagates() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let description = describe_ok();
    let started = Instant::now();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        process::run(
            &command("slow"),
            &description,
            &request(1, vec![]),
            out.path(),
            &Options::default(),
            &Cancel::new(),
            &mut Sinks {
                on_event: &mut |_: &Event| panic!("the handler panics"),
                on_log: &mut |_: &str| {},
            },
        )
    }));
    assert!(caught.is_err(), "the panic must propagate out of `run`");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn after_a_violation_the_output_folder_can_be_removed_at_once() {
    let base = tempfile::tempdir().unwrap();
    let out = base.path().join("seed");
    let outcome = run_default("hold-file-bad-line", &request(1, vec![]), &out);
    assert_eq!(violation_rule(&outcome), "process.json");
    assert!(out.join("held.bin").is_file());
    // On Windows the stopped generator held the file without sharing: it must be gone already.
    // `remove_file` tries once; `remove_dir_all` retries a sharing violation, which hides a race.
    std::fs::remove_file(out.join("held.bin")).unwrap();
    std::fs::remove_dir_all(&out).unwrap();
}

// AC: CE-29.3
#[test]
fn after_a_cancel_the_output_folder_can_be_removed_at_once() {
    warm_up();
    let base = tempfile::tempdir().unwrap();
    let out = base.path().join("seed");
    let cancel = Cancel::new();
    let watcher = {
        let cancel = cancel.clone();
        let file = out.join("holder.pid");
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(20);
            while Instant::now() < until && !file.exists() {
                std::thread::sleep(Duration::from_millis(20));
            }
            cancel.cancel();
        })
    };
    let (outcome, _) = run_mode(
        "hold-file-child",
        &request(1, vec![]),
        &out,
        &Options::default(),
        &cancel,
    );
    watcher.join().unwrap();
    assert!(matches!(outcome, Outcome::Cancelled), "{outcome:?}");
    assert!(out.join("held-by-child.bin").is_file());
    // The grandchild held the file (without sharing on Windows) and the pipes: it must be gone.
    // `remove_file` tries once; `remove_dir_all` retries a sharing violation, which hides a race.
    std::fs::remove_file(out.join("held-by-child.bin")).unwrap();
    std::fs::remove_dir_all(&out).unwrap();
}

#[test]
fn a_relative_out_with_a_cwd_is_the_same_folder_for_the_child_and_the_check() {
    // Under the target folder, so the caller's folder and `base` are on the same drive.
    std::fs::create_dir_all(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let base = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let cwd = base.path().join("work");
    std::fs::create_dir_all(&cwd).unwrap();
    // The caller's folder is not `cwd`, so `out` is made absolute against the caller's.
    let out = base.path().join("out");
    let relative = pathdiff(&out);
    assert!(relative.is_relative(), "{}", relative.display());
    let opts = Options {
        timeout: None,
        cwd: Some(cwd),
    };
    let (outcome, _) = run_mode("ok", &request(1, vec![]), &relative, &opts, &Cancel::new());
    assert!(matches!(outcome, Outcome::Ok(_)), "{outcome:?}");
}

/// `path` relative to the folder of the test process.
fn pathdiff(path: &Path) -> PathBuf {
    let here = std::env::current_dir().unwrap();
    let mut up = PathBuf::new();
    let mut base = here.as_path();
    while !path.starts_with(base) {
        up.push("..");
        match base.parent() {
            Some(parent) => base = parent,
            None => return path.to_path_buf(),
        }
    }
    up.join(path.strip_prefix(base).unwrap())
}

#[test]
fn a_manifest_of_more_than_the_line_cap_is_too_large() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("big-manifest", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.manifest");
    match outcome {
        Outcome::Violation(v) => assert!(v.detail.contains("too large"), "{}", v.detail),
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn a_manifest_that_is_a_symbolic_link_is_a_violation() {
    let out = tempfile::tempdir().unwrap();
    let outcome = run_default("manifest-link", &request(1, vec![]), out.path());
    assert_eq!(violation_rule(&outcome), "process.manifest");
    match outcome {
        Outcome::Violation(v) => assert!(v.detail.contains("symbolic link"), "{}", v.detail),
        other => panic!("{other:?}"),
    }
}

/// Kills the process whose id `<out>/escaped.pid` records, when the test ends.
#[cfg(unix)]
struct KillOnDrop(PathBuf);

#[cfg(unix)]
impl Drop for KillOnDrop {
    fn drop(&mut self) {
        let pid = std::fs::read_to_string(&self.0)
            .ok()
            .and_then(|text| text.trim().parse::<i32>().ok());
        if let Some(pid) = pid {
            let _ = nix::sys::signal::kill(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn a_timeout_ends_the_run_while_a_process_that_left_the_tree_holds_the_pipes() {
    warm_up();
    let out = tempfile::tempdir().unwrap();
    let pid_file = out.path().join("escaped.pid");
    let _kill = KillOnDrop(pid_file.clone());
    let opts = Options {
        // Long enough for the holder to leave the tree first, even on a busy machine.
        timeout: Some(Duration::from_secs(1)),
        cwd: None,
    };
    let started = Instant::now();
    let (outcome, _) = run_mode(
        "escaped-holder",
        &request(1, vec![]),
        out.path(),
        &opts,
        &Cancel::new(),
    );
    let elapsed = started.elapsed();
    assert!(matches!(outcome, Outcome::TimedOut), "{outcome:?}");
    // The timeout (1 s), then the bounded wait for the stopped tree (5 s), which the holder's open
    // pipes make last to its end; the holder lives 30 s, so the run did not wait for it.
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    // The holder left the tree before the timeout and still runs.
    let pid: u32 = std::fs::read_to_string(&pid_file)
        .expect("the holder recorded its id before the timeout")
        .trim()
        .parse()
        .unwrap();
    assert!(!gone(pid), "the holder must outlive the run");
}
