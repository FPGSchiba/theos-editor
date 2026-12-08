//! A child's process tree: the per-OS code that starts a child so that it can be stopped together
//! with every process it starts (P46 §5.3, P09 §5.2).
//!
//! [`Tree::spawn`] starts the child; [`Tree::stop`] ends the whole tree, for instance on a cancel.
//! A tree that is not stopped is left as it is on Unix; on Windows, dropping the tree closes its
//! job, which ends any process of the child's that is still running.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::Tree;
#[cfg(windows)]
pub use windows::Tree;

#[cfg(test)]
mod tests {
    use std::io;
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::Tree;

    fn long_running() -> Command {
        #[cfg(windows)]
        let command = {
            let mut command = Command::new("ping");
            command.args(["-n", "30", "127.0.0.1"]);
            command
        };
        #[cfg(unix)]
        let command = {
            let mut command = Command::new("sleep");
            command.arg("30");
            command
        };
        command
    }

    #[test]
    fn stop_twice_is_harmless() -> io::Result<()> {
        let (tree, mut child) = Tree::spawn(&mut long_running())?;
        tree.stop();
        tree.stop();
        let started = Instant::now();
        child.wait()?;
        assert!(started.elapsed() < Duration::from_secs(5));
        Ok(())
    }
}
