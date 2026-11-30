// Loading the page of an open record tab again (P11 §5.9, P12 §5.2): after a sync lists its file
// as changed, and after the tab's own save or command undo or redo, which P06 indexes itself, so no
// sync lists them (pinned by `a_sync_after_record_save_does_not_list_the_saved_file`). Read mode,
// the header and the tab's title then show what is on disk. Such a write may also change the links
// into the other open records, which P06 reindexes and no sync lists either, so their pages load
// again too, and every session's draft is asked again (`recheckDrafts`).

import { commands } from '../../lib/ipc/bindings';
import { call, failureText } from '../../lib/ipc/client';
import { recordKey } from '../../lib/record-key';
import { recheckDrafts } from './editor/draft.svelte';
import { pages, storePage } from './pages.svelte';
import { closeRecordTab, codexTabs } from './tabs.svelte';

/**
 * After the tab `key` wrote its file (a save, a command undo or redo): loads the pages of that tab
 * and of every other open tab again, and asks every session's draft again.
 */
export async function reloadAfterWrite(key: string): Promise<void> {
  recheckDrafts();
  const others = codexTabs.records.map((tab) => tab.key).filter((at) => at !== key);
  await Promise.all([key, ...others].map(reloadPage));
}

/**
 * Loads the page of the open file `key` again; its tab takes the new title and kind. The page
 * comes from that file only: an answer for another file closes the tab, whose id is returned to be
 * named as deleted, and never moves it onto that file's key. Without an open tab it does nothing.
 */
export async function reloadPage(key: string): Promise<string | null> {
  const opened = codexTabs.records.find((tab) => tab.key === key);
  if (opened === undefined) {
    return null;
  }
  const { id } = opened;
  try {
    const page = await call(commands.recordView(id, opened.path));
    const tab = codexTabs.records.find((t) => t.key === key);
    if (tab === undefined) {
      return null;
    }
    const { record } = page.header;
    if (recordKey(record) !== key) {
      closeRecordTab(key);
      return tab.id;
    }
    storePage(key, page);
    tab.title = record.title ?? id;
    tab.kind = record.kind;
  } catch (failure) {
    pages.error = `${id} could not be reloaded: ${failureText(failure)}`;
  }
  return null;
}
