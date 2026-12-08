//! `describe` and `run` of a process generator, as outcomes.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::ops::ControlFlow;
use std::path::Path;
use std::process::ExitStatus;

use super::drive::{Ended, Handlers, LINE_MAX, drive};
use super::{Cancel, Options, Outcome};
use crate::rules::{self, Violation};
use crate::{Description, Event, Manifest, Request};

/// Runs `<command…> describe` and checks its answer, one JSON object. The first rule of
/// [`rules::describe`] it breaks is the [`Outcome::Violation`].
#[must_use]
pub fn describe(command: &[OsString], opts: &Options, cancel: &Cancel) -> Outcome<Description> {
    match describe_unchecked(command, opts, cancel) {
        Outcome::Ok(description) => match rules::describe(&description).into_iter().next() {
            Some(first) => Outcome::Violation(first),
            None => Outcome::Ok(description),
        },
        other => other,
    }
}

/// Like [`describe`], but the answer is only parsed, not checked against [`rules::describe`]:
/// the caller gets every violation by applying the rules itself.
#[must_use]
pub fn describe_unchecked(
    command: &[OsString],
    opts: &Options,
    cancel: &Cancel,
) -> Outcome<Description> {
    let mut text = Vec::new();
    let mut on_line = |line: &[u8]| {
        text.extend_from_slice(line);
        text.push(b'\n');
        if text.len() > LINE_MAX {
            return ControlFlow::Break(Violation::new(
                "process.line",
                format!("the answer of `describe` is longer than {LINE_MAX} bytes"),
            ));
        }
        ControlFlow::Continue(())
    };
    let mut last_log = None;
    let mut on_log = |line: &str| last_log = Some(line.to_owned());
    let ended = drive(
        command,
        &[OsString::from("describe")],
        opts,
        cancel,
        &mut Handlers {
            on_line: &mut on_line,
            on_log: &mut on_log,
        },
    );
    let status = match settle(ended, last_log.as_deref()) {
        Ok(status) => status,
        Err(outcome) => return outcome,
    };
    if let Some(failed) = failure(status, last_log.as_deref()) {
        return failed;
    }
    match serde_json::from_slice(&text) {
        Ok(description) => Outcome::Ok(description),
        Err(error) => violation(
            "process.json",
            format!("`describe` printed no valid answer: {error}"),
        ),
    }
}

/// Where a run reports to: every event in order, every line of stderr.
pub struct Sinks<'a> {
    /// Called with every event the generator prints.
    pub on_event: &'a mut dyn FnMut(&Event),
    /// Called with every line the generator prints on stderr.
    pub on_log: &'a mut dyn FnMut(&str),
}

/// Runs `<command…> run --request <file> --out <out>` and checks what it did.
///
/// `description` is the generator's answer to `describe`, which the manifest rules compare with.
/// The request is written to a temporary file that is deleted when the run ends. A run that ends
/// with an `error` event, or a non-zero exit, is [`Outcome::Failed`]; one that exits zero without
/// exactly one `done` event, or whose manifest breaks a rule, is an [`Outcome::Violation`].
///
/// After a clean exit, descendants the generator left running are ended on Windows (the job is
/// closed) but not on Unix; `docs/generators.md` §3 requires generators to leave nothing behind.
///
/// When the run stopped the tree (a cancel, the timeout or a violation), `run` returns once the
/// generator has exited and every process that held its stdout or stderr has closed them, so the
/// files they held in `out` are closed and the folder can be removed. A process that left the
/// tree and keeps a pipe open is waited for at most 5 s.
#[must_use]
pub fn run(
    command: &[OsString],
    description: &Description,
    request: &Request,
    out: &Path,
    opts: &Options,
    cancel: &Cancel,
    sinks: &mut Sinks<'_>,
) -> Outcome<Manifest> {
    // The child and the manifest check must see the same folder, whatever `opts.cwd` is.
    let out = &match std::path::absolute(out) {
        Ok(out) => out,
        Err(error) => {
            return failed(format!(
                "the output folder `{}` is unusable: {error}",
                out.display()
            ));
        }
    };
    let request_file = match write_request(request) {
        Ok(file) => file,
        Err(error) => return failed(format!("could not write the request file: {error}")),
    };
    let mut args = vec![OsString::from("run"), OsString::from("--request")];
    args.push(request_file.as_os_str().to_owned());
    args.push(OsString::from("--out"));
    args.push(out.as_os_str().to_owned());

    let mut done: Option<String> = None;
    let mut error: Option<String> = None;
    let mut last_log: Option<String> = None;
    let on_event = &mut *sinks.on_event;
    let on_log = &mut *sinks.on_log;
    let mut on_line = |line: &[u8]| {
        let event: Event = match serde_json::from_slice(line) {
            Ok(event) => event,
            Err(e) => {
                return ControlFlow::Break(Violation::new(
                    "process.json",
                    format!("a line of stdout is not an event: {e}"),
                ));
            }
        };
        on_event(&event);
        match event {
            Event::Done { manifest } if done.is_some() => ControlFlow::Break(Violation::new(
                "process.done-twice",
                format!("a second `done` event names `{manifest}`"),
            )),
            Event::Done { manifest } => {
                done = Some(manifest);
                ControlFlow::Continue(())
            }
            Event::Error { message } => {
                error = Some(message);
                ControlFlow::Continue(())
            }
            Event::Progress { .. } => ControlFlow::Continue(()),
        }
    };
    let mut log = |line: &str| {
        on_log(line);
        last_log = Some(line.to_owned());
    };
    let ended = drive(
        command,
        &args,
        opts,
        cancel,
        &mut Handlers {
            on_line: &mut on_line,
            on_log: &mut log,
        },
    );
    let status = match settle(ended, last_log.as_deref()) {
        Ok(status) => status,
        Err(outcome) => return outcome,
    };
    if let Some(message) = error {
        return Outcome::Failed {
            message,
            exit: status.code(),
        };
    }
    if let Some(failed) = failure(status, last_log.as_deref()) {
        return failed;
    }
    let Some(manifest_name) = done else {
        return violation(
            "process.no-done",
            "the generator exited without a `done` event",
        );
    };
    check_manifest(&manifest_name, description, request, out)
}

/// Writes the request to a temporary file whose deletion is tied to the returned path.
fn write_request(request: &Request) -> std::io::Result<tempfile::TempPath> {
    let mut file = tempfile::Builder::new()
        .prefix("theos-request-")
        .suffix(".json")
        .tempfile()?;
    serde_json::to_writer(&mut file, request).map_err(std::io::Error::other)?;
    file.flush()?;
    // The handle is closed so that the generator can open the file on every OS.
    Ok(file.into_temp_path())
}

/// Reads the manifest the `done` event names and applies the manifest and output rules.
fn check_manifest(
    name: &str,
    description: &Description,
    request: &Request,
    out: &Path,
) -> Outcome<Manifest> {
    let Some(inside) = rules::path::relative_inside(name) else {
        return violation(
            "process.manifest",
            format!("the manifest `{name}` is not a relative path inside the output folder"),
        );
    };
    if rules::linked_component(out, &inside) {
        return violation(
            "process.manifest",
            format!("the manifest `{name}` is a symbolic link"),
        );
    }
    let bytes = match read_capped(&out.join(&inside)) {
        Ok(bytes) if bytes.len() > LINE_MAX => {
            return violation(
                "process.manifest",
                format!("the manifest `{name}` is too large (more than {LINE_MAX} bytes)"),
            );
        }
        Ok(bytes) => bytes,
        Err(error) => {
            return violation(
                "process.manifest",
                format!("the manifest `{name}` could not be read: {error}"),
            );
        }
    };
    let manifest: Manifest = match serde_json::from_slice(&bytes) {
        Ok(manifest) => manifest,
        Err(error) => {
            return violation(
                "process.manifest",
                format!("the manifest `{name}` is not valid: {error}"),
            );
        }
    };
    let found = rules::manifest(&manifest, description, request, out)
        .into_iter()
        .chain(rules::out_dir(&manifest, name, out))
        .next();
    match found {
        Some(first) => Outcome::Violation(first),
        None => Outcome::Ok(manifest),
    }
}

/// Reads at most one byte more than [`LINE_MAX`], so a longer file shows as too long.
fn read_capped(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(LINE_MAX as u64 + 1)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The exit status of a process that ended on its own; every other end is already an outcome.
fn settle<T>(
    ended: std::io::Result<Ended>,
    last_log: Option<&str>,
) -> Result<ExitStatus, Outcome<T>> {
    match ended {
        Ok(Ended::Exited(status)) => Ok(status),
        Ok(Ended::Cancelled) => Err(Outcome::Cancelled),
        Ok(Ended::TimedOut) => Err(Outcome::TimedOut),
        Ok(Ended::Violation(violation)) => Err(Outcome::Violation(violation)),
        Err(error) => Err(failed(match last_log {
            Some(line) => format!("the generator could not be run: {error} ({line})"),
            None => format!("the generator could not be run: {error}"),
        })),
    }
}

/// `Failed` for a process that exited with a failure; `None` when it exited with success.
fn failure<T>(status: ExitStatus, last_log: Option<&str>) -> Option<Outcome<T>> {
    if status.success() {
        return None;
    }
    let message = match last_log {
        Some(line) => format!("the generator exited with {status}: {line}"),
        None => format!("the generator exited with {status}"),
    };
    Some(Outcome::Failed {
        message,
        exit: status.code(),
    })
}

fn failed<T>(message: String) -> Outcome<T> {
    Outcome::Failed {
        message,
        exit: None,
    }
}

fn violation<T>(rule: &'static str, detail: impl Into<String>) -> Outcome<T> {
    Outcome::Violation(Violation {
        rule,
        detail: detail.into(),
    })
}
