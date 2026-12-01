// What every setting control gets from its row (P14 §5.10).

import type { SettingEntry, SettingValue } from '../../lib/ipc/bindings';

/** The props of a setting control. */
export interface ControlProps {
  /** The setting, with its value and type. */
  entry: SettingEntry;
  /** Whether the control cannot be used, for instance while the file it writes is broken. */
  disabled: boolean;
  /** Saves `value`; resolves to whether the write was accepted (a refused one leaves the old value). */
  save: (value: SettingValue) => Promise<boolean>;
  /** Removes a stored secret; resolves to whether it worked. Only the secret control uses it. */
  clear: () => Promise<boolean>;
}
