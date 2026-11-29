// What the app says about itself (`app_info`): its version and the OS, which picks Ctrl or Cmd.

import { commands } from '../ipc/bindings';
import { failureText } from '../ipc/client';
import { asOs, platformOs, type Os } from '../keymap';

/**
 * The app's version, licence and OS. `version` and `license` are empty until `app_info` answered;
 * `os` starts as the webview's platform, so the first paint already has the right title bar, and
 * `app_info` is the authority.
 */
export const app = $state<{ version: string; license: string; os: Os }>({
  version: '',
  license: '',
  os: typeof navigator === 'undefined' ? 'windows' : platformOs(navigator.platform),
});

/**
 * Asks the app for its version and OS. On a failure the defaults stay, and the result is the
 * failure as text; else `null`.
 */
export async function loadApp(): Promise<string | null> {
  try {
    const info = await commands.appInfo();
    app.version = info.version;
    app.license = info.license;
    app.os = asOs(info.os);
    return null;
  } catch (failure) {
    return `The app did not say its version and OS: ${failureText(failure)}`;
  }
}
