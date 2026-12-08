//! Starting a command in a process tree and supervising it until it ends.
//!
//! One thread reads stdout, one reads stderr and one waits for the process; they send what they
//! find over a channel, and the calling thread alone handles it: it calls the handlers, polls the
//! cancel flag and the deadline every [`POLL`], and stops the tree when a run must end early.
//! The three threads are detached and own what they use: they are never joined, so a process that
//! escaped the tree and keeps a pipe open cannot hold a run. Such a reader ends when the last
//! holder closes the pipe; its sends fail harmlessly once the run is over. The readers only
//! forward lines and the waiter only reaps, so none of them touches what the caller uses after
//! the run.
//!
//! Whenever the tree is stopped, the run waits until the process exited and both pipes are
//! closed, at most [`STOP_WAIT`]: when [`drive`] returns, every process of the tree that held a
//! pipe has exited and closed its files (on Windows a closed job ends its processes
//! asynchronously), unless that bound passed because a process that left the tree holds a pipe.

use std::collections::VecDeque;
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

/// How long a stopped tree is waited for: until the process exited and both pipes are closed.
/// Only a process that left the tree and holds a pipe makes the wait last this long.
const STOP_WAIT: Duration = Duration::from_secs(5);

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
    let (sender, receiver) = mpsc::channel();
    let for_stdout = sender.clone();
    std::thread::spawn(move || read_stdout(stdout, &for_stdout));
    let for_stderr = sender.clone();
    std::thread::spawn(move || read_stderr(stderr, &for_stderr));
    std::thread::spawn(move || {
        // The receiver is gone only when the run already ended.
        let _ = sender.send(Msg::Exited(child.wait()));
    });
    let mut supervisor = Supervisor::new(receiver, &tree, handlers);
    // A handler that panics must not leave the tree running.
    let supervised = catch_unwind(AssertUnwindSafe(|| supervisor.supervise(cancel, deadline)));
    let ended = match supervised {
        Ok(ended) => ended,
        Err(panic) => {
            supervisor.stop_for_violation();
            // The unwinding drops the tree, which on Windows closes the job.
            resume_unwind(panic);
        }
    };
    // Whatever way the run ended, a pipe that is still open is held by a process of the tree, whose
    // group is then alive (no id reuse): stop it. A process that left the tree may hold it
    // instead; it is out of reach, and the run waits for it at most `STOP_WAIT`.
    if supervisor.open_pipes > 0 {
        supervisor.stop_tree();
    }
    // The tree is dropped when this returns; on Windows closing the job ends every process left
    // in it. The detached threads are not joined.
    ended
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
                    if sender.send(Msg::TooLong).is_err() {
                        return;
                    }
                    // The pipe is dropped here: nothing more of it is read.
                    break;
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
    /// Messages taken from the channel but not handled yet, oldest first; they come before
    /// anything still in the channel.
    pending: VecDeque<Msg>,
    tree: &'a Tree,
    handlers: &'a mut Handlers<'h>,
    /// Pipes (stdout, stderr) that have not reported their end.
    open_pipes: u8,
    /// Whether the tree was stopped; it is stopped at most once, as its process id may be reused
    /// once the child is reaped.
    stopped: bool,
    /// Whether the exit of the process was received; its group may be gone then.
    exited: bool,
}

impl<'a, 'h> Supervisor<'a, 'h> {
    fn new(receiver: Receiver<Msg>, tree: &'a Tree, handlers: &'a mut Handlers<'h>) -> Self {
        Supervisor {
            receiver,
            pending: VecDeque::new(),
            tree,
            handlers,
            open_pipes: 2,
            stopped: false,
            exited: false,
        }
    }
}

impl Supervisor<'_, '_> {
    /// The next message, waiting at most `timeout` for one.
    fn next(&mut self, timeout: Duration) -> Result<Msg, RecvTimeoutError> {
        match self.pending.pop_front() {
            Some(msg) => Ok(msg),
            None => self.receiver.recv_timeout(timeout),
        }
    }

    /// Moves what the channel holds now to the pending messages.
    fn take_queued(&mut self) {
        while let Ok(msg) = self.receiver.try_recv() {
            self.pending.push_back(msg);
        }
    }

    /// Counts the exit and the closed pipes among the pending messages and drops the rest: lines
    /// of a run that is stopped are not handled.
    fn count_pending(&mut self) {
        while let Some(msg) = self.pending.pop_front() {
            self.count(&msg);
        }
    }

    /// Records the exit or the end of a pipe; other messages change nothing.
    fn count(&mut self, msg: &Msg) {
        match msg {
            Msg::Exited(_) => self.exited = true,
            Msg::StdoutClosed | Msg::StderrClosed => {
                self.open_pipes = self.open_pipes.saturating_sub(1);
            }
            Msg::Line(_) | Msg::TooLong | Msg::Log(_) => {}
        }
    }

    /// Stops the tree, unless that was done already, and waits until it is gone
    /// ([`Self::await_stopped`]).
    fn stop_tree(&mut self) {
        if !self.stopped {
            self.stopped = true;
            self.tree.stop();
            self.await_stopped();
        }
    }

    /// Waits, at most [`STOP_WAIT`], until the process exited and both pipes are closed: then
    /// every process of the tree that held a pipe is gone, and with it every file it held open
    /// (on Windows a closed job ends its processes asynchronously). A process that left the tree
    /// and holds a pipe cannot keep the run beyond the bound.
    fn await_stopped(&mut self) {
        let end = Instant::now() + STOP_WAIT;
        while !self.exited || self.open_pipes > 0 {
            let left = end.saturating_duration_since(Instant::now());
            match self.next(left) {
                Ok(msg) => self.count(&msg),
                Err(_) => break,
            }
        }
    }

    /// Stops the tree for a violation (or a panic of a handler). When the process already exited
    /// and no pipe is open, its group may be gone and its id reused, so nothing is killed.
    fn stop_for_violation(&mut self) {
        self.take_queued();
        self.count_pending();
        if !self.exited || self.open_pipes > 0 {
            self.stop_tree();
        }
    }

    /// Ends the run for `violation`, stopping the tree if it may still run.
    fn violation(&mut self, violation: Violation) -> Ended {
        self.stop_for_violation();
        Ended::Violation(violation)
    }

    fn supervise(&mut self, cancel: &Cancel, deadline: Option<Instant>) -> io::Result<Ended> {
        loop {
            if cancel.is_cancelled() {
                return self.stop(Stop::Cancelled);
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                return self.stop(Stop::TimedOut);
            }
            match self.next(POLL) {
                Ok(Msg::Exited(status)) => {
                    self.exited = true;
                    return Ok(self.after_exit(status?));
                }
                Ok(msg) => {
                    if let Some(violation) = self.handle(msg) {
                        return Ok(self.violation(violation));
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
            msg @ (Msg::StdoutClosed | Msg::StderrClosed | Msg::Exited(_)) => {
                self.count(&msg);
                None
            }
        }
    }

    /// The process exited: reads what is left in the pipes, then answers.
    fn after_exit(&mut self, status: ExitStatus) -> Ended {
        let end = Instant::now() + DRAIN_GRACE;
        while self.open_pipes > 0 {
            let left = end.saturating_duration_since(Instant::now());
            match self.next(left) {
                Ok(msg) => {
                    if let Some(violation) = self.handle(msg) {
                        return self.violation(violation);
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
    /// in which case its result stands: what it printed before the exit is handled as usual.
    fn stop(&mut self, why: Stop) -> io::Result<Ended> {
        self.take_queued();
        if self.pending.iter().any(|msg| matches!(msg, Msg::Exited(_))) {
            // The exit is pending, so this loop reaches it without waiting.
            loop {
                match self.next(Duration::ZERO) {
                    Ok(Msg::Exited(status)) => {
                        self.exited = true;
                        return Ok(self.after_exit(status?));
                    }
                    Ok(msg) => {
                        if let Some(violation) = self.handle(msg) {
                            return Ok(self.violation(violation));
                        }
                    }
                    Err(_) => return Err(gone()),
                }
            }
        }
        self.count_pending();
        self.stop_tree();
        Ok(match why {
            Stop::Cancelled => Ended::Cancelled,
            Stop::TimedOut => Ended::TimedOut,
        })
    }
}

fn gone() -> io::Error {
    io::Error::other("a thread that supervises the generator ended without an answer")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A status of exit code 0, as the waiter would send it.
    #[cfg(unix)]
    fn success() -> ExitStatus {
        std::os::unix::process::ExitStatusExt::from_raw(0)
    }

    /// A status of exit code 0, as the waiter would send it.
    #[cfg(windows)]
    fn success() -> ExitStatus {
        std::os::windows::process::ExitStatusExt::from_raw(0)
    }

    #[test]
    fn a_cancel_that_races_a_normal_exit_keeps_the_lines_before_it() {
        // A real tree, so the supervisor has one; the child lists the tests and exits. It is
        // reaped only at the end, so its id cannot be reused while the test runs.
        let mut command = Command::new(std::env::current_exe().unwrap());
        command
            .arg("--list")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        let (tree, mut child) = Tree::spawn(&mut command).unwrap();
        let (sender, receiver) = mpsc::channel();
        for msg in [
            Msg::Line(br#"{"event":"done","manifest":"manifest.json"}"#.to_vec()),
            Msg::StdoutClosed,
            Msg::StderrClosed,
            Msg::Exited(Ok(success())),
        ] {
            sender.send(msg).unwrap();
        }
        let mut lines = Vec::new();
        let mut on_line = |line: &[u8]| {
            lines.push(line.to_vec());
            ControlFlow::Continue(())
        };
        let mut on_log = |_: &str| {};
        let mut handlers = Handlers {
            on_line: &mut on_line,
            on_log: &mut on_log,
        };
        let cancel = Cancel::new();
        cancel.cancel();
        let mut supervisor = Supervisor::new(receiver, &tree, &mut handlers);
        let ended = supervisor.supervise(&cancel, None).unwrap();
        let stopped = supervisor.stopped;
        drop(supervisor);
        assert!(matches!(ended, Ended::Exited(status) if status.success()));
        assert!(!stopped, "a tree that exited on its own is not stopped");
        assert_eq!(lines.len(), 1, "the `done` line before the exit is handled");
        drop(sender);
        child.wait().unwrap();
    }
}
