<script lang="ts">
  import { invoke } from '@tauri-apps/api/core';
  import { desktop } from '../../lib/api';
  import { attempt, toasts } from '../../lib/state/toasts.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Toggle from '../../lib/ui/Toggle.svelte';

  interface Clipper {
    on: boolean;
    address: string;
    code: string | null;
    problem: string | null;
  }
  let clipper = $state.raw<Clipper | null>(null);
  if (desktop) void attempt(() => invoke<Clipper>('clipper_status')).then((c) => c && (clipper = c));

  async function set(on: boolean) {
    clipper = (await attempt(() => invoke<Clipper>('clipper_set', { on }))) ?? clipper;
  }

  async function copy(text: string) {
    await navigator.clipboard.writeText(text);
    toasts.show('Copied.');
  }
</script>

<div class="rows">
  <p class="prose">
    The clipper is a browser extension that saves an article, a selection or a picture into Clippings, together with its address. It is in
    the clipper folder of HuangNotes; the README says how to add it to your browser.
  </p>
  {#if clipper}
    <Toggle checked={clipper.on} label="Accept clippings from this computer" help="Only programs on this computer that know the code can send something." onchange={set} />
    {#if clipper.problem}<p class="problem" role="alert">{clipper.problem}</p>{/if}
    {#if clipper.on && clipper.code}
      <div class="code">
        <span class="name">Code for the extension</span>
        <code>{clipper.code}</code>
        <Button icon="copy" onclick={() => copy(clipper!.code!)}>Copy</Button>
      </div>
    {/if}
  {:else if !desktop}
    <p class="prose">
      In the extension choose A server, enter {location.origin}, and use a token from Settings, Devices as the code.
    </p>
  {/if}
</div>

<style>
  .code {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: 6px 10px;
  }
  .name {
    grid-column: 1 / -1;
    font-size: var(--t-2);
    font-weight: 560;
  }
  code {
    padding: 8px 10px;
    border-radius: var(--r-2);
    background: var(--panel);
    font: var(--t-2) var(--mono);
    overflow-wrap: anywhere;
    user-select: all;
  }
  .problem {
    color: var(--bad);
  }
</style>
