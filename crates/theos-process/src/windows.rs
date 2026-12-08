//! Windows: the child runs in a job with kill-on-close; closing the job ends every process in it.

use std::io;
use std::os::windows::io::AsRawHandle;
use std::process::{Child, Command};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use win32job::Job;

/// How long a child whose assignment failed is given to finish exiting (the order of P46 §5.3's
/// cancel bound).
const EXIT_GRACE: Duration = Duration::from_millis(50);

/// How often an exiting child is checked within [`EXIT_GRACE`].
const EXIT_POLL: Duration = Duration::from_millis(1);

/// The job that holds the child and every process it starts; none when the child exited before
/// it could join one, or once [`Tree::stop`] has closed it.
pub struct Tree {
    job: Mutex<Option<Job>>,
}

impl Tree {
    /// Makes a job that ends its processes when it is closed, starts the child and puts it into the
    /// job at once; every process the child starts afterwards joins the job too.
    ///
    /// A child that exits before it can join the job runs on without one; a child that runs
    /// outside the job is killed and the assignment's error returned.
    ///
    /// # Errors
    ///
    /// The job cannot be made or set up, the process cannot start, or it runs outside the job.
    pub fn spawn(command: &mut Command) -> io::Result<(Tree, Child)> {
        let job = Job::create()?;
        let mut info = job.query_extended_limit_info()?;
        info.limit_kill_on_job_close();
        job.set_extended_limit_info(&info)?;
        let mut child = command.spawn()?;
        let job = enter(job, &mut child)?;
        Ok((
            Tree {
                job: Mutex::new(job),
            },
            child,
        ))
    }

    /// Closes the job, which ends the child and every process in it. The child is waited for
    /// elsewhere; a second call finds the job closed and does nothing.
    pub fn stop(&self) {
        let job = match self.job.lock() {
            Ok(mut job) => job.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        drop(job);
    }

    /// Ends the tree's lifetime: closes the job, which ends every process still in it.
    pub fn close(self) {
        self.stop();
    }
}

/// Puts `child` into `job` and returns the job, or none when `child` has already exited.
///
/// The assignment races the child's exit: a fast child (`git --version`) can exit before this thread
/// gets to run again, and Windows refuses to put an exited process into a job ("Access is
/// denied"). Such a run goes on without a job: no tree is left to stop, and its exit status
/// and output are collected as usual.
///
/// Windows refuses a process that is already exiting before its handle is signalled, so a single
/// `try_wait` right after the refusal can still see the child running; the child is therefore given
/// [`EXIT_GRACE`] to finish exiting before it counts as running.
fn enter(job: Job, child: &mut Child) -> io::Result<Option<Job>> {
    match job.assign_process(child.as_raw_handle() as isize) {
        Ok(()) => Ok(Some(job)),
        Err(error) => {
            assignment_failed(child, error.into())?;
            Ok(None)
        }
    }
}

/// Handles a failed assignment of `child` to its job: fine when `child` exits within
/// [`EXIT_GRACE`]; otherwise `child` runs outside the job, so it is killed and `error` returned.
fn assignment_failed(child: &mut Child, error: io::Error) -> io::Result<()> {
    if exits_within(child, EXIT_GRACE) {
        return Ok(());
    }
    // the child runs outside the job: end it as well as std can, then report.
    let _ = child.kill();
    let _ = child.wait();
    Err(error)
}

/// Whether `child` has exited or exits within `grace`, checked every [`EXIT_POLL`].
fn exits_within(child: &mut Child, grace: Duration) -> bool {
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) if Instant::now() < deadline => thread::sleep(EXIT_POLL),
            Ok(None) | Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Read;
    use std::process::Stdio;

    use super::*;

    fn git(args: &[&str]) -> io::Result<Child> {
        Command::new("git")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
    }

    #[test]
    fn git_that_exited_before_the_assignment_keeps_its_result() -> io::Result<()> {
        // The race of a fast `git --version` on a loaded machine, made certain: git has exited
        // before it is put into the job, which Windows refuses.
        let mut child = git(&["--version"])?;
        let status = child.wait()?;
        let job = enter(Job::create()?, &mut child)?;
        assert!(job.is_none(), "an exited process cannot join a job");
        let mut stdout = String::new();
        child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("no stdout"))?
            .read_to_string(&mut stdout)?;
        assert!(status.success(), "{status:?}");
        assert!(stdout.starts_with("git version "), "{stdout:?}");
        Ok(())
    }

    #[test]
    fn a_git_that_finishes_exiting_after_the_first_check_counts_as_exited() -> io::Result<()> {
        // `hash-object --stdin` runs until its input ends; closing the pipe makes it exit a
        // moment later, after the first check. The long grace keeps the test free of timing.
        let mut child = git(&["hash-object", "--stdin"])?;
        assert!(child.try_wait()?.is_none(), "git waits for its input");
        drop(child.stdin.take());
        assert!(exits_within(&mut child, Duration::from_secs(30)));
        Ok(())
    }

    #[test]
    fn a_failed_assignment_while_git_runs_kills_git_and_is_an_error() -> io::Result<()> {
        // `hash-object --stdin` waits for its input, so git is still running here.
        let mut child = git(&["hash-object", "--stdin"])?;
        let refused = io::Error::from(io::ErrorKind::PermissionDenied);
        let result = assignment_failed(&mut child, refused);
        assert_eq!(
            result.err().map(|error| error.kind()),
            Some(io::ErrorKind::PermissionDenied)
        );
        let status = child.try_wait()?;
        assert!(status.is_some_and(|status| !status.success()), "{status:?}");
        Ok(())
    }
}
