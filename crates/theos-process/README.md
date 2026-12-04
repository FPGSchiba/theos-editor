# theos-process

Library. The per-OS code that starts a child process so that it can be stopped together with
every process it starts (P46 §5.3, moved here from `theos-vcs` in P09 §5.2).

| Item | What it does |
|---|---|
| `Tree::spawn(&mut Command)` | Starts the child in a new process group (Unix) or in a job with kill-on-close (Windows) and returns the `Tree` and the `Child` |
| `Tree::stop(&self)` | Ends the whole tree; idempotent. The child is waited for by the caller |

Used by `theos-vcs` for the git cancel. A tree that is not stopped is left as it is on Unix; on
Windows, the job lives as long as the `Tree` value, and dropping the tree closes it, which ends any process of the child that still runs.
The crate depends on `tracing`, `win32job` (Windows) and `nix` (Unix).
