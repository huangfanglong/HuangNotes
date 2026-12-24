<script lang="ts">
  import { untrack } from 'svelte';
  import { call, reason } from '../../lib/api';
  import { library } from '../../lib/state/library.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Dialog from '../../lib/ui/Dialog.svelte';
  import Field from '../../lib/ui/Field.svelte';

  let { then, onclose }: { then?: () => unknown; onclose: () => void } = $props();

  const first = untrack(() => library.protection === 'unset');
  let password = $state('');
  let again = $state('');
  let problem = $state<string | null>(null);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (first && password !== again) {
      problem = 'The two passwords differ.';
      return;
    }
    busy = true;
    problem = null;
    try {
      library.protection = await call(first ? 'protect.set' : 'protect.unlock', { password });
      onclose();
      void then?.();
    } catch (e) {
      problem = reason(e);
    }
    busy = false;
  }
</script>

<Dialog title={first ? 'Password for protected notes' : 'Unlock protected notes'} width={420} {onclose}>
  <form id="unlock" onsubmit={submit}>
    {#if first}
      <p>One password opens all protected notes, on every device. Nobody can recover it, so write it down.</p>
    {/if}
    <Field label="Password" error={first ? null : problem} help={first ? 'At least 8 characters.' : undefined}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={password} autofocus required autocomplete="off" />
    </Field>
    {#if first}
      <Field label="Type it again" error={problem}><input type="password" bind:value={again} required autocomplete="off" /></Field>
    {/if}
  </form>
  {#snippet actions()}
    <Button onclick={onclose}>Cancel</Button>
    <Button kind="solid" type="submit" form="unlock" {busy}>{first ? 'Set password' : 'Unlock'}</Button>
  {/snippet}
</Dialog>

<style>
  form {
    display: grid;
    gap: 14px;
  }
  p {
    color: var(--ink-2);
    text-wrap: pretty;
  }
</style>
