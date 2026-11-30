<!-- The New project panel (P14 §5.9, screen 09): the kind, then the form of a content project or of
     adopting a folder, and the exact theos.toml that will be written (`project_manifest`, 150 ms
     after the last change). Create and Adopt open the project; a refused form shows why. -->
<script lang="ts">
  import { commands, type NewProjectSpec, type StartKind } from '../lib/ipc/bindings';
  import { call, failureText } from '../lib/ipc/client';
  import { pickFolder } from '../lib/ipc/dialog';
  import { showProject } from '../lib/state/project.svelte';
  import { say } from '../lib/state/notice.svelte';
  import { closeNewProject, start } from '../lib/state/start.svelte';
  import { folderName } from './rows';

  /** How long the form is quiet before the preview asks for the manifest again. */
  const PREVIEW_DELAY_MS = 150;

  /** The notice when the new repository has no pre-commit hook. */
  const NO_HOOK =
    'The pre-commit hook was not installed in the new project; `theos hook install` installs it.';

  type Kind = 'content' | 'existing';

  let kind = $state<Kind>('content');
  let name = $state('');
  let location = $state('');
  let startWith = $state<StartKind>('skeleton');
  let git = $state(true);
  let remote = $state('');
  /** The parts the user switched off; every other optional part is on. */
  let off = $state<Record<string, boolean>>({});
  /** Whether the user typed the name, so a folder picked later does not replace it. */
  let named = false;
  /** Whether the name was filled from the folder, not typed. */
  let fromFolder = false;
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let preview = $state<string | null>(null);
  let previewFailure = $state<string | null>(null);

  /** The parts the backend lists for a new project. */
  const parts = $derived(start.view?.parts ?? []);
  const isOn = (id: string): boolean => off[id] !== true;
  const adopting = $derived(kind === 'existing');
  const ready = $derived(name.trim() !== '' && location.trim() !== '' && !busy);

  /** The parts that are checked and can change, in the form's order. */
  const chosenParts = $derived(
    parts.filter((part) => !part.always && isOn(part.id)).map((part) => part.id),
  );

  /** The form as `project_manifest` and `project_create` read it. */
  const spec = $derived<NewProjectSpec>({
    name: name.trim(),
    kind: 'content',
    parts: chosenParts,
    start: adopting ? 'empty' : startWith,
    git: adopting ? false : git,
    remote: adopting || remote.trim() === '' ? null : remote.trim(),
  });

  // The preview follows the form: one call 150 ms after the last change, and none without a name.
  $effect(() => {
    const asked = spec;
    if (asked.name === '') {
      preview = null;
      previewFailure = null;
      return;
    }
    let current = true;
    const timer = setTimeout(() => {
      call(commands.projectManifest(asked)).then(
        (text) => {
          if (current) {
            preview = text;
            previewFailure = null;
          }
        },
        (error: unknown) => {
          if (current) {
            preview = null;
            previewFailure = failureText(error);
          }
        },
      );
    }, PREVIEW_DELAY_MS);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  });

  /** Sets the location; adopting a folder names the project after it until the user types a name. */
  function setLocation(path: string): void {
    location = path;
    if (adopting && !named) {
      name = folderName(path);
      fromFolder = true;
    }
  }

  async function browse(): Promise<void> {
    try {
      const path = await pickFolder(adopting ? 'Folder to adopt' : 'Where to create the project');
      if (path !== null) {
        setLocation(path);
      }
    } catch (error) {
      failure = `The folder dialog failed: ${failureText(error)}`;
    }
  }

  function choose(next: Kind): void {
    kind = next;
    failure = null;
    if (next === 'existing' && !named) {
      name = folderName(location);
      fromFolder = name !== '';
    } else if (next === 'content' && fromFolder && !named) {
      name = '';
      fromFolder = false;
    }
  }

  async function submit(): Promise<void> {
    busy = true;
    failure = null;
    try {
      if (adopting) {
        showProject(await call(commands.projectAdopt(location.trim(), spec.name, spec.parts)));
      } else {
        const created = await call(commands.projectCreate(location.trim(), spec));
        showProject(created.project);
        if (spec.git && !created.hook_installed) {
          say(NO_HOOK);
        }
      }
      closeNewProject();
    } catch (error) {
      failure = failureText(error);
    } finally {
      busy = false;
    }
  }
</script>

<section class="tu-window is-hot panel" aria-label="New project">
  <div class="tu-tabbar">
    <div class="tu-tabbar__title">New project</div>
    <div class="tu-tabbar__ctrls">
      <button class="close" type="button" aria-label="Close panel" onclick={closeNewProject}
        >✕</button
      >
    </div>
  </div>
  <div class="tu-window__body body">
    <div class="group" role="radiogroup" aria-label="Kind">
      <span class="tu-label tu-label--xs">Kind</span>
      <button class="kind" class:is-on={kind === 'content'} type="button" role="radio"
        aria-checked={kind === 'content'} onclick={() => choose('content')}>
        <span class="tu-mono kind-glyph" aria-hidden="true">◈</span>
        <span class="inst-label">Content project</span>
        <span class="inst-body tu-dim"
          >Codex, Scripts, Concepts, Maps, Review. Markdown records in git.</span
        >
      </button>
      <button class="kind off" type="button" role="radio" aria-checked="false" aria-disabled="true">
        <span class="tu-mono kind-glyph" aria-hidden="true">▲</span>
        <span class="inst-label">Game project <span class="tu-mono tu-dim">· later</span></span>
        <span class="inst-body tu-dim"
          >Scenes and play-in-editor on top of content. Needs the engine extension.</span
        >
      </button>
      <button class="kind" class:is-on={adopting} type="button" role="radio"
        aria-checked={adopting} onclick={() => choose('existing')}>
        <span class="tu-mono kind-glyph" aria-hidden="true">⊞</span>
        <span class="inst-label">From an existing folder</span>
        <span class="inst-body tu-dim"
          >Adds a theos.toml to a folder you already have, such as a fresh clone of the repo.</span
        >
      </button>
    </div>

    <div class="tu-fm">
      <div class="tu-fm__row">
        <span class="tu-fm__key">Name</span>
        <span class="tu-fm__val">
          <label class="tu-input grow">
            <input
              type="text"
              aria-label="Project name"
              bind:value={name}
              oninput={() => (named = true)}
            />
          </label>
        </span>
      </div>
      <div class="tu-fm__row">
        <span class="tu-fm__key">Location</span>
        <span class="tu-fm__val">
          <label class="tu-input grow">
            <input
              type="text"
              aria-label="Location"
              value={location}
              oninput={(event) => setLocation(event.currentTarget.value)}
            />
          </label>
          <button class="tu-iconbtn" type="button" aria-label="Browse" onclick={() => void browse()}
            >⋯</button
          >
        </span>
      </div>
      {#if !adopting}
        <div class="tu-fm__row">
          <span class="tu-fm__key">Start with</span>
          <span class="tu-fm__val">
            <span class="tu-seg" role="group" aria-label="Start with">
              <button class="tu-seg__opt" class:is-active={startWith === 'empty'} type="button"
                aria-pressed={startWith === 'empty'} onclick={() => (startWith = 'empty')}>Empty</button
              >
              <button class="tu-seg__opt" class:is-active={startWith === 'skeleton'} type="button"
                aria-pressed={startWith === 'skeleton'} onclick={() => (startWith = 'skeleton')}
                >Tower skeleton</button
              >
            </span>
          </span>
        </div>
        <div class="tu-fm__row">
          <span class="tu-fm__key">Git</span>
          <span class="tu-fm__val">
            <button class="tu-toggle flat" class:is-on={git} type="button" role="switch"
              aria-checked={git} aria-label="Git: init repo + first commit"
              onclick={() => (git = !git)}>
              <span class="tu-toggle__track"></span>init repo + first commit
            </button>
          </span>
        </div>
        <div class="tu-fm__row">
          <span class="tu-fm__key">Remote</span>
          <span class="tu-fm__val">
            <label class="tu-input grow">
              <input
                type="text"
                aria-label="Remote URL"
                placeholder="optional · add later"
                bind:value={remote}
              />
            </label>
          </span>
        </div>
      {/if}
    </div>
    <p class="inst-body tu-dim hint">
      A folder on a synced or streamed drive is not detected; use a local disk.
    </p>

    <div class="group">
      <span class="tu-label tu-label--xs">Parts</span>
      <div class="parts">
        {#each parts as part (part.id)}
          <button
            class="tu-check flat"
            class:is-on={part.always || isOn(part.id)}
            type="button"
            role="checkbox"
            aria-checked={part.always || isOn(part.id)}
            aria-label={part.label}
            disabled={part.always}
            onclick={() => (off[part.id] = isOn(part.id))}
          >
            <span class="tu-check__box" aria-hidden="true"></span>{part.label}
            {#if part.always}<span class="tu-mono tu-mute data-xs" aria-hidden="true">always</span>{/if}
          </button>
        {/each}
        <span class="tu-check dim"
          ><span class="tu-check__box" aria-hidden="true"></span>Engine ⊘ not installed</span
        >
      </div>
    </div>

    <div class="group">
      <span class="tu-row"
        ><span class="tu-label tu-label--xs">Writes</span
        ><span class="tu-mono tu-dim data-sm">theos.toml</span></span
      >
      <pre class="tu-code" aria-label="Writes theos.toml">{#if preview !== null}{preview}{:else if previewFailure !== null}{previewFailure}{:else}Enter a name to see the file.{/if}</pre>
    </div>

    {#if failure !== null}
      <p class="inst-body failure" role="alert">{failure}</p>
    {/if}
    <div class="buttons">
      <button class="tu-btn tu-btn--secondary" type="button" onclick={closeNewProject}>Cancel</button>
      <button class="tu-btn tu-btn--primary" type="button" disabled={!ready} onclick={() => void submit()}
        >{adopting ? 'Adopt folder' : 'Create project'}</button
      >
    </div>
  </div>
</section>

<style>
  .panel {
    flex: 0 1 420px;
    min-width: 300px;
  }

  .body {
    padding: var(--sp-14);
    gap: var(--sp-14);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: var(--sp-6);
  }

  .close {
    width: 22px;
    background: transparent;
    border: 0;
    padding: 0;
    color: inherit;
    cursor: pointer;
  }

  .close:hover {
    color: var(--text);
  }

  .kind {
    display: grid;
    grid-template-columns: 22px minmax(0, 1fr);
    gap: var(--sp-2) var(--sp-8);
    width: 100%;
    padding: 9px var(--sp-10);
    background: var(--panel);
    border: 1px solid var(--border);
    text-align: left;
    color: var(--text);
    cursor: pointer;
  }

  .kind.is-on {
    border-color: var(--sig-attention);
    background: color-mix(in srgb, var(--sig-attention) 8%, var(--panel));
  }

  .kind.off {
    cursor: not-allowed;
    color: var(--textDim);
  }

  .kind-glyph {
    grid-row: span 2;
    color: var(--textDim);
  }

  .kind.is-on .kind-glyph {
    color: var(--sig-attention);
  }

  .grow {
    flex: 1;
  }

  .hint {
    margin: 0;
  }

  .flat {
    background: transparent;
    border: 0;
    padding: 0;
    cursor: pointer;
  }

  .flat:disabled {
    cursor: not-allowed;
  }

  .parts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--sp-6) var(--sp-10);
  }

  .dim {
    color: var(--textDim);
  }

  .failure {
    margin: 0;
    color: var(--sig-reject);
  }

  .buttons {
    margin-top: auto;
    display: flex;
    gap: var(--sp-6);
    justify-content: flex-end;
  }
</style>
