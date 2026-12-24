<script lang="ts">
  import { call } from '../../lib/api';
  import { lockNotes } from '../../lib/commands';
  import { library } from '../../lib/state/library.svelte';
  import { attempt, toasts } from '../../lib/state/toasts.svelte';
  import { askText } from '../../lib/ui/ask.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import { ask } from '../../lib/ui/dialogs.svelte';
  import Field from '../../lib/ui/Field.svelte';

  let lockAfter = $state(10);
  $effect(() => {
    void call<number | null>('local.get', { key: 'lockAfter' }).then((value) => (lockAfter = value ?? 10), () => {});
  });

  async function change() {
    const old = await askText({ title: 'Present password', action: 'Next', secret: true });
    if (old === null) return;
    const next = await askText({ title: 'New password', action: 'Change it', secret: true });
    if (next === null) return;
    await attempt(async () => {
      await call('protect.change', { old, new: next });
      toasts.show('The password was changed.');
    });
  }
</script>

<div class="rows">
  <p class="prose">
    A protected note is encrypted on this device: its title, text, history, pictures. One password opens all of them for a while. You
    protect a note from its menu in the tree.
  </p>
  <p class="prose">Nobody can recover the password. Without it, protected notes are lost.</p>
  <div class="buttons">
    {#if library.protection === 'unset'}
      <Button kind="solid" icon="lock-simple" onclick={() => ask.unlock()}>Choose a password</Button>
    {:else if library.protection === 'locked'}
      <Button kind="solid" icon="lock-simple-open" onclick={() => ask.unlock()}>Unlock</Button>
    {:else}
      <Button kind="solid" icon="lock-simple" onclick={lockNotes}>Lock now</Button>
    {/if}
    {#if library.protection !== 'unset'}<Button onclick={change}>Change the password</Button>{/if}
  </div>
  <Field label="Lock by itself">
    <select
      value={String(lockAfter)}
      onchange={(e) => {
        lockAfter = Number(e.currentTarget.value);
        void attempt(() => call('local.set', { key: 'lockAfter', value: lockAfter }));
      }}
    >
      <option value="5">After 5 minutes without use</option>
      <option value="10">After 10 minutes without use</option>
      <option value="30">After half an hour without use</option>
      <option value="120">After two hours without use</option>
      <option value="0">Only when I lock or close HuangNotes</option>
    </select>
  </Field>
</div>
