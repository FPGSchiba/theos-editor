// The byte oracle (spec §5.14, CE-34.1), ported from P10's harness
// (`research/P10-prose-editor/app/src/harness/{oracle,anchor,frontmatter,types}.ts`): the file an
// edit must leave behind is the original with the edit's text change applied by the test, never by
// the editor. Everything works on the LF form of the original, because the editor holds LF text and
// offsets are UTF-16 code units of it; a CRLF original is expected to save as its LF form (spec
// §4.2, P06 §5.3: the one exception to G5 Jann has made). Anchors resolve against the original.

/** Where an edit happens: the nth (1-based) occurrence of `find`, plus `offset` code units. */
export interface Anchor {
  find: string;
  occurrence?: number;
  offset?: number;
}

/** One change of a text: `from`..`to` (UTF-16 offsets) becomes `insert`. */
export interface TextChange {
  from: number;
  to: number;
  insert: string;
}

/** The beat attributes in the order a new one is inserted in (P10's `BEAT_KEY_ORDER`). */
export const BEAT_KEY_ORDER = ['at', 'with', 'says', 'reveals', 'when'] as const;
/** A beat attribute's key. */
export type BeatKey = (typeof BEAT_KEY_ORDER)[number];

/** A plain insert or delete, the steps of an `undo-all` edit. */
export type SimpleEdit = { id: string } & (
  | { kind: 'insert'; at: Anchor; text: string }
  | { kind: 'delete'; at: Anchor; length: number; backward?: boolean }
);

/** One edit of the manifest (P10's `ScriptedEdit`). */
export type ScriptedEdit =
  | SimpleEdit
  | ({ id: string } & (
      | { kind: 'beat-param'; beat: number; key: BeatKey; value: string }
      | { kind: 'note-state'; note: string; state: string }
      | { kind: 'link-insert'; at: Anchor; query: string; pick: string }
      | { kind: 'link-delete'; link: Anchor }
      | { kind: 'select-all-type'; text: string }
      | { kind: 'paste'; at: Anchor; plain: string; html?: string }
      | {
          kind: 'external';
          local: { at: Anchor; text: string };
          external: { at: Anchor; text: string };
        }
      | { kind: 'undo-all'; edits: SimpleEdit[] }
    ));

/** The LF form of a text: CRLF and a lone CR become LF. */
export function toLf(text: string): string {
  return text.replace(/\r\n?/g, '\n');
}

/**
 * The offset of `anchor` in `text`: the start of the nth non-overlapping occurrence of `find` plus
 * `offset`. Throws when the occurrence does not exist or the offset leaves the text.
 */
export function resolveAnchor(text: string, anchor: Anchor): number {
  const { find, occurrence = 1, offset = 0 } = anchor;
  if (find === '') {
    throw new Error('anchor: find must not be empty');
  }
  let start = -1;
  for (let seen = 0; seen < occurrence; seen += 1) {
    start = text.indexOf(find, start === -1 ? 0 : start + find.length);
    if (start === -1) {
      throw new Error(`anchor: ${JSON.stringify(find)} has no occurrence ${occurrence}`);
    }
  }
  const resolved = start + offset;
  if (resolved < 0 || resolved > text.length) {
    throw new Error(`anchor: ${JSON.stringify(find)} plus offset ${offset} is outside the text`);
  }
  return resolved;
}

/**
 * The front matter as P10's harness split it: the opening `---` line through the first closing
 * `---` line and the line break behind it. A `---` in the body is a thematic break.
 */
export function frontMatterOf(text: string): string {
  return /^---\r?\n(?:[\s\S]*?\r?\n)?---(?:\r?\n|$)/.exec(text)?.[0] ?? '';
}

interface Line {
  start: number;
  /** The offset of the line's line break, or the text's length for the last line. */
  end: number;
  text: string;
}

function linesOf(text: string): Line[] {
  const lines: Line[] = [];
  let start = 0;
  for (;;) {
    const newline = text.indexOf('\n', start);
    if (newline === -1) {
      lines.push({ start, end: text.length, text: text.slice(start) });
      return lines;
    }
    lines.push({ start, end: newline, text: text.slice(start, newline) });
    start = newline + 1;
  }
}

const insertAt = (at: number, insert: string): TextChange => ({ from: at, to: at, insert });

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/** `beat-param`: the value of an attribute line changes, or a new line goes in by BEAT_KEY_ORDER. */
function beatParam(text: string, edit: { beat: number; key: BeatKey; value: string }): TextChange {
  const lines = linesOf(text);
  const heading = new RegExp(`^## Beat ${edit.beat}\\b`);
  const index = lines.findIndex((line) => heading.test(line.text));
  const headingLine = lines[index];
  if (headingLine === undefined) {
    throw new Error(`beat-param: there is no "## Beat ${edit.beat}" heading`);
  }
  const attributes: Array<{ key: string; gap: string; rest: string; line: Line }> = [];
  for (let i = index + 1; i < lines.length; i += 1) {
    const line = lines[i];
    const match = line === undefined ? null : /^([a-z]+)::([ \t]*)([\s\S]*)$/.exec(line.text);
    if (line === undefined || match === null) {
      break;
    }
    attributes.push({ key: match[1] ?? '', gap: match[2] ?? '', rest: match[3] ?? '', line });
  }
  const existing = attributes.find((attribute) => attribute.key === edit.key);
  if (existing !== undefined) {
    // `key::` and the spaces after it stay; an empty value gets one space.
    const from = existing.line.start + existing.key.length + 2 + existing.gap.length;
    const bare = existing.gap === '' && existing.rest === '';
    return { from, to: existing.line.end, insert: bare ? ` ${edit.value}` : edit.value };
  }
  const order: readonly string[] = BEAT_KEY_ORDER;
  const rank = order.indexOf(edit.key);
  let after = headingLine;
  let afterRank = -1;
  for (const attribute of attributes) {
    const attributeRank = order.indexOf(attribute.key);
    if (attributeRank > afterRank && attributeRank < rank) {
      afterRank = attributeRank;
      after = attribute.line;
    }
  }
  const line = `${edit.key}:: ${edit.value}`;
  return after.end < text.length ? insertAt(after.end + 1, `${line}\n`) : insertAt(text.length, `\n${line}`);
}

/** The last segment of a note's title line when it is a state. */
const NOTE_STATE = /^(?:open|dropped|resolved by \[\[[^\]]*\]\])$/;

/** `note-state`: the last segment of the note's title line becomes the new state. */
function noteState(text: string, edit: { note: string; state: string }): TextChange {
  const title = new RegExp(`^> \\[!note\\] ${escapeRegExp(edit.note)}(?: · .*)?$`, 's');
  const line = linesOf(text).find((candidate) => title.test(candidate.text));
  if (line === undefined) {
    throw new Error(`note-state: there is no note ${JSON.stringify(edit.note)}`);
  }
  const segments = line.text.split(' · ');
  const last = segments.length > 1 ? segments[segments.length - 1] : undefined;
  if (last !== undefined && NOTE_STATE.test(last)) {
    segments[segments.length - 1] = edit.state;
  } else {
    segments.push(edit.state);
  }
  return { from: line.start, to: line.end, insert: segments.join(' · ') };
}

/** `link-delete`: the link goes from its `[[` through the closing `]]`. */
function linkDelete(text: string, link: Anchor): TextChange {
  const from = resolveAnchor(text, link);
  if (!text.startsWith('[[', from)) {
    throw new Error('link-delete: the anchor does not point at a "[["');
  }
  const close = text.indexOf(']]', from + 2);
  if (close === -1) {
    throw new Error('link-delete: the link has no closing "]]"');
  }
  return { from, to: close + 2, insert: '' };
}

/**
 * The text changes `edit` stands for, as offsets into `text` (an LF text). An `undo-all` edit
 * stands for none: its expected file is the original.
 */
export function changesOf(text: string, edit: ScriptedEdit): TextChange[] {
  switch (edit.kind) {
    case 'insert':
      return [insertAt(resolveAnchor(text, edit.at), edit.text)];
    case 'delete': {
      const at = resolveAnchor(text, edit.at);
      if (edit.backward === true) {
        // Backspace never reaches into the front matter.
        const from = Math.min(at, Math.max(at - edit.length, frontMatterOf(text).length));
        return [{ from, to: at, insert: '' }];
      }
      return [{ from: at, to: Math.min(at + edit.length, text.length), insert: '' }];
    }
    case 'beat-param':
      return [beatParam(text, edit)];
    case 'note-state':
      return [noteState(text, edit)];
    case 'link-insert':
      return [insertAt(resolveAnchor(text, edit.at), `[[${edit.pick}]]`)];
    case 'link-delete':
      return [linkDelete(text, edit.link)];
    case 'select-all-type':
      return [{ from: frontMatterOf(text).length, to: text.length, insert: edit.text }];
    case 'paste':
      return [insertAt(resolveAnchor(text, edit.at), toLf(edit.plain))];
    case 'external':
      return [
        insertAt(resolveAnchor(text, edit.local.at), edit.local.text),
        insertAt(resolveAnchor(text, edit.external.at), edit.external.text),
      ];
    case 'undo-all':
      return [];
  }
}

/** `text` with `changes` applied (offsets into `text`). */
export function applyChanges(text: string, changes: readonly TextChange[]): string {
  // The last change first, so the offsets of the earlier ones stay valid.
  return [...changes]
    .sort((a, b) => b.from - a.from)
    .reduce((acc, change) => acc.slice(0, change.from) + change.insert + acc.slice(change.to), text);
}

/** The file `edit` must leave behind: the LF form of `original` with the edit's changes. */
export function oracle(original: string, edit: ScriptedEdit): string {
  const text = toLf(original);
  return applyChanges(text, changesOf(text, edit));
}
