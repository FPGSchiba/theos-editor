// The copied P10 corpus (`corpus/README.md`) as the byte tests read it: the manifest, each file's
// bytes, and the `record_open` answer the page gets for a file.

import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { toLf, type ScriptedEdit } from './oracle';

/** One file of the manifest. */
export interface CorpusFile {
  /** The file's path under `corpus/`. */
  path: string;
  /** The line ends the file has on disk. */
  lineEnds: 'lf' | 'crlf';
  /** The edits made on the file, each from the file as it is. */
  edits: ScriptedEdit[];
}

const CORPUS = fileURLToPath(new URL('./corpus/', import.meta.url));

/** The files of `corpus/manifest.json`. */
export function corpusFiles(): CorpusFile[] {
  const manifest = JSON.parse(readFileSync(join(CORPUS, 'manifest.json'), 'utf8')) as {
    files: CorpusFile[];
  };
  return manifest.files;
}

/** The file's text exactly as it is on disk (CRLF kept). */
export function sourceOf(file: CorpusFile): string {
  return readFileSync(join(CORPUS, file.path), 'utf8');
}

/** A UTF-16 range, as on the wire. */
interface Range16 {
  from: number;
  to: number;
}

/**
 * Test-only: the front range of an LF text as Rust's `front_range` gives it (`draft/open.rs`), from
 * 0 to the end of the closing `---` line, its line break excluded; `null` without front matter.
 * JavaScript string offsets are UTF-16 code units, as the wire's are.
 */
export function frontRange(text: string): Range16 | null {
  if (!text.startsWith('---\n')) {
    return null;
  }
  let start = 4;
  for (;;) {
    const newline = text.indexOf('\n', start);
    const end = newline === -1 ? text.length : newline;
    if (text.slice(start, end) === '---') {
      return { from: 0, to: end };
    }
    if (newline === -1) {
      return null;
    }
    start = newline + 1;
  }
}

/** A synthetic base: the byte tests only read the text a save sends. */
export const FAKE_BASE = 'synthetic-base-of-the-corpus-file';

/** What `record_open` answers for `file`: its LF text, as Rust's `open` would. */
export function openAnswer(file: CorpusFile): {
  text: string;
  base: string;
  was_crlf: boolean;
  front: Range16 | null;
} {
  const source = sourceOf(file);
  const text = toLf(source);
  return { text, base: FAKE_BASE, was_crlf: text !== source, front: frontRange(text) };
}
