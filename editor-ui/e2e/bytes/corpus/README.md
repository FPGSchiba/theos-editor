# Byte-oracle corpus

A copy of P10's corpus (`research/P10-prose-editor/corpus/records/` and `manifest.json`), used by
`e2e/bytes.spec.ts` to prove CE-34.1 (saving leaves untouched bytes identical). It is copied, not
imported: nothing in `editor-ui/` reads from `research/` (decision 0001).

Every record here is a synthetic fixture made for P10, not canon: each file says so in its first
front-matter comment, and the `origin` of each manifest entry names the data-model example it
follows or `synthetic`. Add no lore.

`records/` keeps its bytes exactly; `records/things/synthetic-crlf.md` has CRLF line ends, so the
root `.gitattributes` marks the folder `-text`. Do not re-save these files with an editor that
changes line ends.
