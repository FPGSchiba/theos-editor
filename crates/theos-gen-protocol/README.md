# theos-gen-protocol

Library. The types of the generator protocol (`docs/generators.md` §3), shared by the editor and
by generator tools: the `describe` answer, the run request, the events and the manifest.

| Item | What it does |
|---|---|
| `PROTOCOL` | The protocol version, 1 |
| `Description`, `Recipe`, `InputDecl` | The answer of `describe`; unknown input types are kept as `InputDecl::Other` |
| `Request`, `Note` | The request file of `run` |
| `Event` | A stdout line while running: `progress`, `done`, `error` |
| `Manifest`, `Frame`, `Level` | The manifest a run writes; unknown keys are kept in `rest` |
| `rules::{describe, inputs, manifest, out_dir}` | Pure checks that return `Violation { rule, detail }`; manifest rules are listed in `MANIFEST_RULES` |
| `process::{describe, describe_unchecked, run, Cancel, Options, Outcome, Sinks}` | The stdio client: runs a process generator, reads its events, stops its whole process tree on a cancel, a timeout or a violation, and turns the result into an `Outcome` |
| `conformance::{check, Report}` | The check of `cargo xtask generator-check`: describes a generator, runs one recipe and lists the violations |
| `fake_generator`, `fake_generator_path` (feature `fake`) | Build the fake generator and give its path, for the tests of other crates |
| `theos-fake-generator` (example) | A fake process generator for tests; per mode it breaks one rule of the protocol. Built without coverage by `fake_generator()`; never shipped |
