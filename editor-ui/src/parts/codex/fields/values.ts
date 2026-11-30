// What the field editors read from a draft's typed value and the ops they ask `record_patch` for.
// The value comes from Rust (`DraftField.value`); nothing here parses YAML.

import type { FieldEditorView, FieldValue, PatchOpView, ViewLink } from '../../../lib/ipc/bindings';

/** What a field editor is given: the field, how it is edited, and where its ops go. */
export interface FieldEdit {
  /** The field's key. */
  key: string;
  /** How the side panel edits it. */
  editor: FieldEditorView;
  /** Whether the kind requires the field. */
  required: boolean;
  /** Sends ops for the field to the buffer. */
  onpatch: (ops: PatchOpView[]) => void;
}

/** The text of a scalar value: a text, a tier, or a link's id; empty for anything else. */
export function textOf(value: FieldValue | null): string {
  switch (value?.type) {
    case 'text':
    case 'tier':
      return value.value;
    case 'link':
      return value.value.id;
    default:
      return '';
  }
}

/** The texts of a list's items (ids for links); a scalar is a list of one. */
export function itemsOf(value: FieldValue | null): string[] {
  if (value === null) {
    return [];
  }
  if (value.type === 'list') {
    return value.value.map(textOf);
  }
  const text = textOf(value);
  return text === '' ? [] : [text];
}

/** The links of a link or list value; a text item is a link Rust did not resolve. */
export function linksOf(value: FieldValue | null): ViewLink[] {
  if (value === null) {
    return [];
  }
  if (value.type === 'list') {
    return value.value.flatMap(linksOf);
  }
  if (value.type === 'link') {
    return [value.value];
  }
  const id = textOf(value);
  return id === '' ? [] : [{ id, fragment: null, shown: null, target: null }];
}

/** Writes `key` as the text `value`. */
export function setText(key: string, value: string): PatchOpView {
  return { op: 'set', key, value: { type: 'text', value } };
}

/** Writes `key` as the list `items`. */
export function setList(key: string, items: string[]): PatchOpView {
  return { op: 'set', key, value: { type: 'list', value: items } };
}
