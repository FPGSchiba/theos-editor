// The control of each value type (P14 §5.10, CE-39.1): a map from the kind of a setting's
// `value_type` to the component that edits it. A new type is one component and one entry here.

import type { Component } from 'svelte';

import type { SettingType } from '../../lib/ipc/bindings';
import BoolControl from './BoolControl.svelte';
import ChoiceControl from './ChoiceControl.svelte';
import FolderControl from './FolderControl.svelte';
import SecretControl from './SecretControl.svelte';
import TextControl from './TextControl.svelte';
import type { ControlProps } from './types';

/** The kinds of value types: a choice carries its choices, so its type is the object form. */
export type ControlKind = 'bool' | 'text' | 'folder' | 'choice' | 'secret';

/** The component of each kind. */
export const CONTROLS: Record<ControlKind, Component<ControlProps>> = {
  bool: BoolControl,
  text: TextControl,
  folder: FolderControl,
  choice: ChoiceControl,
  secret: SecretControl,
};

/** The kind of a value type. */
export function controlKind(type: SettingType): ControlKind {
  return typeof type === 'string' ? type : 'choice';
}
