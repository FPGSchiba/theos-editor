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
