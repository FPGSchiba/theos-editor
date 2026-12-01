// Settings (P14 §5.10), from reference screen 10-settings: the page tree (236 px), the page with
// its search and scope, and a right column (320 px) with the file of the scope shown, how the
// layers stack and two notes. The form is generated from the backend's view, so a new part's page
// needs nothing here. Start draws the same windows when no project is open (`Settings.svelte`).

import { activeScope, currentPage, pickScope } from '../../lib/state/settings.svelte';
import FilePanel from '../../settings/FilePanel.svelte';
import NotesPanel from '../../settings/NotesPanel.svelte';
import Page from '../../settings/Page.svelte';
import PageTree from '../../settings/PageTree.svelte';
import StackPanel from '../../settings/StackPanel.svelte';
import { column, row, windowOf, type Preset, type TabSelection } from '../layout';

/** The file tabs: Project file first, as in the mockup. The scope shown is the tab. */
const fileTab: TabSelection = {
  get index() {
    return activeScope() === 'project' ? 0 : 1;
  },
  select(index) {
    pickScope(index === 0 ? 'project' : 'user');
  },
};

export const settings: Preset = {
  id: 'settings',
  windows: row(
    ['0 0 236px', windowOf({ id: 'settings-pages', tabs: ['Settings'], component: PageTree })],
    [
      '1 1 560px',
      windowOf({
        id: 'settings-page',
        get tabs() {
          return [currentPage()?.title ?? 'Page'];
        },
        component: Page,
      }),
    ],
    [
      '0 1 320px',
      column(
        [
          '0 0 auto',
          windowOf({
            id: 'settings-files',
            tabs: ['Project file', 'User file'],
            component: FilePanel,
            selected: fileTab,
          }),
        ],
        [
          '0 0 auto',
          windowOf({ id: 'settings-layers', tabs: ['How settings stack'], component: StackPanel }),
        ],
        ['1 1 auto', windowOf({ id: 'settings-notes', tabs: ['Notes'], component: NotesPanel })],
      ),
    ],
  ),
};
