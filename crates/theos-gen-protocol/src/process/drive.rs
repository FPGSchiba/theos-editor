//! Starting a command in a process tree and supervising it until it ends.
//!
//! One thread reads stdout, one reads stderr and one waits for the process; they send what they
//! find over a channel, and the calling thread alone handles it: it calls the handlers, polls the
//! cancel flag and the deadline every [`POLL`], and stops the tree when a run must end early.
//! The tree is dropped before the threads are joined, so a process that kept a pipe open cannot
//! make the join hang.

use std::ffi::OsString;
use std::io::{self, BufReader, Read};
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use theos_process::Tree;

use super::lines::{self, Line};
use super::{Cancel, Options};
use crate::rules::Violation;

/// The longest line of stdout or stderr in bytes, without its line break.
pub(crate) const LINE_MAX: usize = 1 << 20;

/// How often the cancel flag and the deadline are checked.
const POLL: Duration = Duration::from_millis(50);

/// How long the pipes are read after the process exited, before the tree is stopped to close
/// them: a process of the tree may have kept one open.
const DRAIN_GRACE: Duration = Duration::from_secs(1);

/// How a supervised process ended.
pub(crate) enum Ended {
    /// The process exited on its own.
    Exited(ExitStatus),
    /// The cancel flag was set; the tree was stopped.
    Cancelled,
    /// The deadline passed; the tree was stopped.
    TimedOut,
    /// A handler or the line cap found a violation; the tree was stopped.
    Violation(Violation),
}

/// What the supervisor tells its caller.
pub(crate) struct Handlers<'a> {
    /// Called with every line of stdout, in order; `Break` stops the process.
    pub on_line: &'a mut dyn FnMut(&[u8]) -> ControlFlow<Violation>,
    /// Called with every line of stderr.
    pub on_log: &'a mut dyn FnMut(&str),
}

enum Msg {
    Line(Vec<u8>),
    TooLong,
    StdoutClosed,
    Log(String),
    StderrClosed,
    Exited(io::Result<ExitStatus>),
}

/// Runs `command` plus `args` in a process tree and supervises it.
///
/// # Errors
///
/// The process could not be started, or a thread of the supervisor ended without an answer.
pub(crate) fn drive(
    command: &[OsString],
    args: &[OsString],
    opts: &Options,
    cancel: &Cancel,
    handlers: &mut Handlers<'_>,
) -> io::Result<Ended> {
    let (program, fixed) = command
        .split_first()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "the command is empty"))?;
    let mut process = Command::new(resolve_program(program, opts)?);
    process
        .args(fixed)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(cwd) = &opts.cwd {
        process.current_dir(cwd);
    }
    let (tree, mut child) = Tree::spawn(&mut process)?;
    let deadline = opts.timeout.map(|timeout| Instant::now() + timeout);
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    std::thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        let for_stdout = sender.clone();
        scope.spawn(move || read_stdout(stdout, &for_stdout));
        let for_stderr = sender.clone();
        scope.spawn(move || read_stderr(stderr, &for_stderr));
        scope.spawn(move || {
            // The receiver is gone only when the run already ended.
            let _ = sender.send(Msg::Exited(child.wait()));
        });
        let mut supervisor = Supervisor {
            receiver,
            tree: &tree,
            handlers,
            open_pipes: 2,
            stopped: false,
        };
        // A handler that panics must not leave the tree running: the scope joins every thread
        // before it re-raises, and the threads end only when the process does.
        let supervised = catch_unwind(AssertUnwindSafe(|| supervisor.supervise(cancel, deadline)));
        let ended = match supervised {
            Ok(ended) => ended,
            Err(panic) => {
                supervisor.stop_for_violation();
                drop(supervisor);
                drop(tree);
                resume_unwind(panic);
            }
        };
        // Whatever way the run ended, a pipe that is still open is held by a process of the tree,
        // so the group is alive (no id reuse): stop it, or the reader threads never end on Unix.
        if supervisor.open_pipes > 0 {
            supervisor.stop_tree();
        }
        // Before the threads are joined: on Windows closing the job ends processes that hold a
        // pipe open.
        drop(supervisor);
        drop(tree);
        ended
    })
}

/// The program as the child sees it. A relative program with a path separator is relative to
/// the working folder of the run (`Options::cwd`), as the child is started there; a bare name is
/// looked up on the path.
fn resolve_program(program: &OsString, opts: &Options) -> io::Result<PathBuf> {
    let path = PathBuf::from(program);
    let has_separator = path.components().count() > 1;
    match &opts.cwd {
        Some(cwd) if has_separator && path.is_relative() => {
            Ok(std::path::absolute(cwd)?.join(path))
        }
        _ => Ok(path),
    }
}

fn read_stdout(pipe: Option<impl Read>, sender: &Sender<Msg>) {
    if let Some(pipe) = pipe {
        let mut reader = BufReader::new(pipe);
        loop {
            let msg = match lines::read_line(&mut reader, LINE_MAX) {
                Ok(Line::Text(bytes)) => Msg::Line(bytes),
                Ok(Line::TooLong) => {
                    let _ = sender.send(Msg::TooLong);
                    return;
                }
                Ok(Line::End) | Err(_) => break,
            };
            if sender.send(msg).is_err() {
                return;
            }
        }
    }
    let _ = sender.send(Msg::StdoutClosed);
}

fn read_stderr(pipe: Option<impl Read>, sender: &Sender<Msg>) {
    if let Some(pipe) = pipe {
        let mut reader = BufReader::new(pipe);
        loop {
            let text = match lines::read_line(&mut reader, LINE_MAX) {
                Ok(Line::Text(bytes)) => String::from_utf8_lossy(&bytes).into_owned(),
                Ok(Line::TooLong) => {
                    if lines::skip_line(&mut reader).is_err() {
                        break;
                    }
                    "(a line of more than 1 MiB was dropped)".to_owned()
                }
                Ok(Line::End) | Err(_) => break,
            };
            if sender.send(Msg::Log(text)).is_err() {
                return;
            }
        }
    }
    let _ = sender.send(Msg::StderrClosed);
}

/// Why a run is stopped early.
#[derive(Clone, Copy)]
enum Stop {
    Cancelled,
    TimedOut,
}

struct Supervisor<'a, 'h> {
    receiver: Receiver<Msg>,
    tree: &'a Tree,
    handlers: &'a mut Handlers<'h>,
    /// Pipes (stdout, stderr) that have not reported their end.
    open_pipes: u8,
    /// Whether the tree was stopped; it is stopped at most once, as its process id may be reused
    /// once the child is reaped.
    stopped: bool,
}

impl Supervisor<'_, '_> {
    /// Stops the tree, unless that was done already.
    fn stop_tree(&mut self) {
        if !self.stopped {
            self.stopped = true;
            self.tree.stop();
        }
    }

    /// Stops the tree for a violation (or a panic of a handler). When the process already exited
    /// and no pipe is open, its group may be gone and its id reused, so nothing is killed.
    fn stop_for_violation(&mut self) {
        let mut exited = false;
        while let Ok(msg) = self.receiver.try_recv() {
            match msg {
                Msg::Exited(_) => exited = true,
                Msg::StdoutClosed | Msg::StderrClosed => {
                    self.open_pipes = self.open_pipes.saturating_sub(1);
                }
                // Lines of a run that is stopped are not handled.
                Msg::Line(_) | Msg::TooLong | Msg::Log(_) => {}
            }
        }
        if !exited || self.open_pipes > 0 {
            self.stop_tree();
        }
    }

    fn supervise(&mut self, cancel: &Cancel, deadline: Option<Instant>) -> io::Result<Ended> {
        loop {
            if cancel.is_cancelled() {
                return self.stop(Stop::Cancelled);
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return self.stop(Stop::TimedOut);
            }
            match self.receiver.recv_timeout(POLL) {
                Ok(Msg::Exited(status)) => return Ok(self.after_exit(status?)),
                Ok(msg) => {
                    if let Some(violation) = self.handle(msg) {
                        self.stop_for_violation();
                        return Ok(Ended::Violation(violation));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(gone()),
            }
        }
    }

    /// Handles one message that is not the exit; a violation ends the run.
    fn handle(&mut self, msg: Msg) -> Option<Violation> {
        match msg {
            Msg::Line(bytes) => match (self.handlers.on_line)(&bytes) {
                ControlFlow::Continue(()) => None,
                ControlFlow::Break(violation) => Some(violation),
            },
            Msg::TooLong => Some(Violation::new(
                "process.line",
                format!("a line of stdout is longer than {LINE_MAX} bytes"),
            )),
            Msg::Log(text) => {
                tracing::info!(target: "theos_gen_protocol::generator", "{text}");
                (self.handlers.on_log)(&text);
                None
            }
            Msg::StdoutClosed | Msg::StderrClosed => {
                self.open_pipes = self.open_pipes.saturating_sub(1);
                None
            }
            Msg::Exited(_) => None,
        }
    }

    /// The process exited: reads what is left in the pipes, then answers.
    fn after_exit(&mut self, status: ExitStatus) -> Ended {
        let end = Instant::now() + DRAIN_GRACE;
        while self.open_pipes > 0 {
            let left = end.saturating_duration_since(Instant::now());
            match self.receiver.recv_timeout(left) {
                Ok(msg) => {
                    if let Some(violation) = self.handle(msg) {
                        return Ended::Violation(violation);
                    }
                }
                Err(_) => break,
            }
        }
        if self.open_pipes > 0 {
            // A process of the tree holds a pipe open, so its group is still alive and its id
            // cannot have been reused.
            self.stop_tree();
        }
        Ended::Exited(status)
    }

    /// A cancel or the deadline: the tree is stopped, unless the process just exited on its own,
    /// in which case its result stands.
    fn stop(&mut self, why: Stop) -> io::Result<Ended> {
        while let Ok(msg) = self.receiver.try_recv() {
            if let Msg::Exited(status) = msg {
                return Ok(self.after_exit(status?));
            }
            // Lines of a run that is stopped are not handled.
        }
        self.stop_tree();
        loop {
            match self.receiver.recv() {
                Ok(Msg::Exited(_)) => break,
                Ok(_) => {}
                Err(_) => return Err(gone()),
            }
        }
        Ok(match why {
            Stop::Cancelled => Ended::Cancelled,
            Stop::TimedOut => Ended::TimedOut,
        })
    }
}

fn gone() -> io::Error {
    io::Error::other("a thread that supervises the generator ended without an answer")
}
