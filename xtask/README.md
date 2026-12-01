# xtask

Library and binary. The gate tooling (`docs/gate.md`) and the generator conformance checks. Run it
as `cargo xtask`.

## pr-watch

`cargo xtask pr-watch <n> [--interval <seconds>]` watches pull request `n` until it is merged or
closed (default interval 30 s, minimum 10 s). It prints one line per change of state, shaped
`pr #<n> · <STATE> · <next action>`, with the states `MERGED`, `CLOSED`, `CONFLICT`, `FAIL`,
`WAITING FOR JANN`, `BEHIND`, `PENDING` and `GREEN`, and `GITHUB ERROR` after 5 failed polls. It
exits 0 when the pull request is merged or closed, and 1 when it cannot be found or `gh` is not
logged in. Sessions run it under Claude Code's Monitor tool (`CLAUDE.md`, "CI and pull
requests").
