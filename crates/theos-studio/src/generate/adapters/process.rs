//! The `process` adapter: a generator run as a child process through the stdio protocol of
//! `docs/generators.md` §3, with the project root as its working folder.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use theos_gen_protocol::process::{self as client, Cancel, Options, Outcome, Sinks};
use theos_gen_protocol::{Description, Event, Manifest, PROTOCOL, Request};

use super::{AdapterContext, resolve};
use crate::generate::{GenError, Generator, RunEvent, SeedJob};

/// How long `describe` may take.
const DESCRIBE_TIMEOUT: Duration = Duration::from_secs(10);

/// Builds a process generator from the table's `command`, an array of text whose first element
/// is the program.
///
/// # Errors
/// `command` is missing, empty, not all text, or its program is empty.
pub fn build(ctx: &AdapterContext<'_>) -> Result<Box<dyn Generator>, String> {
    let words: Option<Vec<&str>> = ctx
        .table
        .get("command")
        .and_then(|item| item.as_array())
        .map(|array| array.iter().map(|v| v.as_str()).collect::<Option<_>>())
        .unwrap_or_default();
    let Some([first, rest @ ..]) = words.as_deref() else {
        return Err("missing or empty `command`, an array of text".into());
    };
    if first.is_empty() {
        return Err("the program of `command` is empty".into());
    }
    let mut command = vec![program(ctx.project_root, first).into_os_string()];
    command.extend(rest.iter().map(OsString::from));
    Ok(Box::new(ProcessGenerator {
        command,
        cwd: ctx.project_root.to_path_buf(),
        description: OnceLock::new(),
    }))
}

/// A program with a path separator resolves against the project root; a bare name is looked up
/// on `PATH` when it starts.
fn program(root: &Path, program: &str) -> PathBuf {
    if program.contains(['/', '\\']) {
        resolve(root, Path::new(program))
    } else {
        PathBuf::from(program)
    }
}

/// A process generator: its command and working folder, and its first answer to `describe`,
/// which the manifest checks of every run compare with. When `describe` was not called before,
/// the first run describes the generator first, with the same 10 s timeout.
struct ProcessGenerator {
    command: Vec<OsString>,
    cwd: PathBuf,
    description: OnceLock<Description>,
}

impl ProcessGenerator {
    fn options(&self, timeout: Option<Duration>) -> Options {
        Options {
            timeout,
            cwd: Some(self.cwd.clone()),
        }
    }

    fn describe_with(&self, cancel: &Cancel) -> Result<Description, GenError> {
        let described =
            client::describe(&self.command, &self.options(Some(DESCRIBE_TIMEOUT)), cancel);
        let description = outcome(described, "describe")?;
        // A second answer, after a racing call, keeps the first.
        let _ = self.description.set(description.clone());
        Ok(description)
    }
}

impl Generator for ProcessGenerator {
    fn describe(&self) -> Result<Description, GenError> {
        self.describe_with(&Cancel::new())
    }

    fn run(
        &self,
        job: &SeedJob,
        out: &Path,
        events: &mut dyn FnMut(RunEvent),
        cancel: &Cancel,
    ) -> Result<Manifest, GenError> {
        let description = match self.description.get() {
            Some(description) => description.clone(),
            None => self.describe_with(cancel)?,
        };
        let request = request(job)?;
        // Both sinks are called on this thread, one at a time.
        let events = RefCell::new(events);
        let mut on_event = |event: &Event| {
            if let Event::Progress { stage, done, total } = event {
                (events.borrow_mut())(RunEvent::Progress {
                    stage: stage.clone(),
                    done: *done,
                    total: *total,
                });
            }
        };
        let mut on_log = |line: &str| (events.borrow_mut())(RunEvent::Log(line.to_owned()));
        let ran = client::run(
            &self.command,
            &description,
            &request,
            out,
            &self.options(None),
            cancel,
            &mut Sinks {
                on_event: &mut on_event,
                on_log: &mut on_log,
            },
        );
        let result = outcome(ran, "run");
        if result.is_err() {
            discard(out);
        }
        result
    }

    fn memory_estimate(&self, _job: &SeedJob) -> Result<Option<u64>, GenError> {
        Ok(None)
    }
}

/// The protocol request of `job`. A relative `from` is made absolute against the caller's
/// working folder: the generator runs with the project root as its own.
///
/// # Errors
/// [`GenError::Io`] when the working folder cannot be read for a relative `from`.
fn request(job: &SeedJob) -> Result<Request, GenError> {
    let from = job
        .from
        .as_deref()
        .map(|from| {
            std::path::absolute(from).map_err(|source| GenError::Io {
                path: from.to_path_buf(),
                source,
            })
        })
        .transpose()?;
    Ok(Request {
        protocol: PROTOCOL,
        recipe: job.recipe.clone(),
        seed: job.seed,
        inputs: job.inputs.clone(),
        from,
        notes: job.notes.clone(),
    })
}

/// The result of a client call.
fn outcome<T>(outcome: Outcome<T>, call: &str) -> Result<T, GenError> {
    match outcome {
        Outcome::Ok(value) => Ok(value),
        Outcome::Failed {
            message,
            exit: Some(code),
        } => Err(GenError::Failed(format!("{message} (exit code {code})"))),
        Outcome::Failed {
            message,
            exit: None,
        } => Err(GenError::Failed(message)),
        Outcome::Violation(violation) => Err(GenError::Violation(violation)),
        Outcome::Cancelled => Err(GenError::Cancelled),
        Outcome::TimedOut => Err(GenError::Failed(format!("`{call}` timed out"))),
    }
}

/// Empties the seed folder of a run that did not finish, as its outputs are partial (P09 §5.7).
/// The folder itself stays: it belongs to the caller.
fn discard(out: &Path) {
    let entries = match std::fs::read_dir(out) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return,
        Err(error) => {
            tracing::warn!(folder = %out.display(), %error, "could not read the folder of an unfinished run");
            return;
        }
    };
    for entry in entries {
        let removed = entry.and_then(|entry| {
            let path = entry.path();
            if entry.file_type()?.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            }
        });
        if let Err(error) = removed {
            tracing::warn!(folder = %out.display(), %error, "could not empty the folder of an unfinished run");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::Map;
    use toml_edit::{Array, value};

    use super::*;
    use crate::generate::adapters::{ADAPTERS, table};
    use crate::generate::{Cancel, ErrorClass, RunEvent, SeedJob};
    use crate::test_support::TestResult;

    fn fake_process(
        root: &Path,
        mode: &str,
    ) -> Result<Box<dyn Generator>, Box<dyn std::error::Error>> {
        let path = theos_gen_protocol::fake_generator()?;
        let mut table = table("adapter = \"process\"\n")?;
        let mut command = Array::new();
        command.push(path.to_string_lossy().into_owned());
        command.push(mode);
        table.insert("command", value(command));
        let build = ADAPTERS
            .iter()
            .find(|(name, _)| *name == "process")
            .map(|(_, f)| *f)
            .ok_or("no process adapter")?;
        Ok(build(&AdapterContext {
            project_root: root,
            table: &table,
            extra_recipe_dirs: &[],
        })?)
    }

    fn job() -> SeedJob {
        SeedJob {
            recipe: "plain".into(),
            seed: 3,
            inputs: Map::new(),
            from: None,
            notes: Vec::new(),
            memory_budget: None,
        }
    }

    // AC: CE-29.7
    #[test]
    fn the_process_adapter_runs_the_fake_process() -> TestResult {
        let root = tempfile::tempdir()?;
        let generator = fake_process(root.path(), "ok")?;
        let description = generator.describe()?;
        assert_eq!(description.name, "fake");
        assert_eq!(generator.memory_estimate(&job())?, None);
        let out = root.path().join("s3");
        std::fs::create_dir(&out)?;
        let mut events = Vec::new();
        let manifest = generator.run(&job(), &out, &mut |e| events.push(e), &Cancel::new())?;
        assert_eq!(manifest.seed, 3);
        assert_eq!(manifest.recipe, "plain");
        assert!(
            events
                .iter()
                .any(|e| matches!(e, RunEvent::Progress { stage, .. } if stage == "work"))
        );
        Ok(())
    }

    /// A relative `from` reaches the generator, which runs in the project root, as the path the
    /// caller meant: resolved against the caller's working folder.
    #[test]
    fn a_relative_from_reaches_the_generator_as_an_absolute_path() -> TestResult {
        let root = tempfile::tempdir()?;
        let generator = fake_process(root.path(), "ok")?;
        let out = root.path().join("s3");
        std::fs::create_dir(&out)?;
        let relative = Path::new("sources").join("v1-package.json");
        let job = SeedJob {
            from: Some(relative.clone()),
            ..job()
        };
        let manifest = generator.run(&job, &out, &mut |_| {}, &Cancel::new())?;
        let expected = std::env::current_dir()?.join(&relative);
        assert_eq!(
            manifest.results["from_seen"],
            serde_json::json!(expected.display().to_string())
        );
        Ok(())
    }

    // AC: CE-29.7
    #[test]
    fn a_failing_process_run_is_failed_and_leaves_its_folder_empty() -> TestResult {
        let root = tempfile::tempdir()?;
        let generator = fake_process(root.path(), "exit-nonzero")?;
        let out = root.path().join("s3");
        std::fs::create_dir(&out)?;
        let result = generator.run(&job(), &out, &mut |_| {}, &Cancel::new());
        assert_eq!(
            result.map_err(|e| e.class()).err(),
            Some(ErrorClass::Failed)
        );
        assert!(out.is_dir());
        assert_eq!(std::fs::read_dir(&out)?.count(), 0);
        Ok(())
    }

    // AC: CE-29.3
    #[test]
    fn a_cancelled_process_run_leaves_its_folder_existing_and_empty() -> TestResult {
        let root = tempfile::tempdir()?;
        // `slow` mode sleeps in `describe`, so the answer of `ok` mode is given up front.
        let description = fake_process(root.path(), "ok")?.describe()?;
        let path = theos_gen_protocol::fake_generator()?;
        let generator = ProcessGenerator {
            command: vec![path.into_os_string(), "slow".into()],
            cwd: root.path().to_path_buf(),
            description: OnceLock::from(description),
        };
        let out = root.path().join("s3");
        std::fs::create_dir_all(out.join("partial"))?;
        std::fs::write(out.join("s3-base.png.part"), "partial")?;
        let cancel = Cancel::new();
        let result = generator.run(
            &job(),
            &out,
            &mut |event| {
                if matches!(event, RunEvent::Progress { .. }) {
                    cancel.cancel();
                }
            },
            &cancel,
        );
        assert!(
            matches!(result, Err(crate::generate::GenError::Cancelled)),
            "{result:?}"
        );
        assert!(out.is_dir());
        assert_eq!(std::fs::read_dir(&out)?.count(), 0);
        Ok(())
    }

    #[test]
    fn a_table_without_a_command_does_not_build() -> TestResult {
        let root = tempfile::tempdir()?;
        for text in [
            "adapter = \"process\"\n",
            "command = []\n",
            "command = [\"\"]\n",
            "command = [1]\n",
        ] {
            let table = table(text)?;
            let built = build(&AdapterContext {
                project_root: root.path(),
                table: &table,
                extra_recipe_dirs: &[],
            });
            assert!(built.is_err(), "{text}");
        }
        Ok(())
    }

    #[test]
    fn a_relative_program_with_a_separator_resolves_against_the_root() {
        let root = Path::new("project");
        assert_eq!(program(root, "tools/gen"), root.join("tools/gen"));
        assert_eq!(program(root, "python"), Path::new("python"));
    }
}
