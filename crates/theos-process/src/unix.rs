//! Unix: the child runs in its own process group; a `SIGKILL` to the group ends every process in it.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command};

use nix::errno::Errno;
use nix::sys::signal::{Signal, killpg};
use nix::unistd::Pid;

/// The child's process group, whose id is the child's process id.
pub struct Tree {
    group: Pid,
}

impl Tree {
    /// Starts the child in a new process group of its own.
    ///
    /// # Errors
    ///
    /// The error of starting the process.
    pub fn spawn(command: &mut Command) -> io::Result<(Tree, Child)> {
        let mut child = command.process_group(0).spawn()?;
        match i32::try_from(child.id()) {
            Ok(group) => Ok((
                Tree {
                    group: Pid::from_raw(group),
                },
                child,
            )),
            Err(error) => {
                // Not reached: a process id fits `pid_t`. The child cannot be stopped as a group.
                let _ = child.kill();
                let _ = child.wait();
                Err(io::Error::other(error))
            }
        }
    }

    /// Sends `SIGKILL` to the child's process group. Call it before the child is waited for: once
    /// the child is reaped its process group id may be reused. A second call finds no process in
    /// the group and does nothing.
    pub fn stop(&self) {
        match killpg(self.group, Signal::SIGKILL) {
            // No process is left in the group: nothing to stop.
            Ok(()) | Err(Errno::ESRCH) => {}
            Err(error) => {
                tracing::warn!(%error, group = %self.group, "could not stop the child's process group");
            }
        }
    }

    /// Ends the tree's lifetime: on Unix this does nothing, the process group is left as it is.
    pub fn close(self) {}
}
