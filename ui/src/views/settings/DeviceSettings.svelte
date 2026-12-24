<script lang="ts">
  import { devices, session } from '../../lib/api';
  import { attempt } from '../../lib/state/toasts.svelte';
  import { dayOf } from '../../lib/time';
  import { confirm } from '../../lib/ui/ask.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';

  let list = $state.raw<{ name: string; added: number }[]>([]);
  let name = $state('');
  let token = $state<{ name: string; token: string } | null>(null);

  const load = () => attempt(devices.list).then((found) => found && (list = found));
  void load();

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const made = await attempt(() => devices.change({ add: name }));
    if (made?.token) {
      token = { name, token: made.token };
      name = '';
      await load();
    }
  }

  async function remove(device: string) {
    const sure = await confirm({ title: `Remove ${device}?`, text: 'It can no longer sync or send clippings.', action: 'Remove', danger: true });
    if (sure) {
      await attempt(() => devices.change({ remove: device }));
      await load();
    }
  }
</script>

<div class="rows">
  <p class="prose">Each desktop app and each web clipper that uses this server needs a token of its own.</p>
  <ul>
    {#each list as device (device.name)}
      <li>
        <span><strong>{device.name}</strong> <span class="quiet">added {dayOf(device.added * 1000)}</span></span>
        <Button onclick={() => remove(device.name)}>Remove</Button>
      </li>
    {/each}
  </ul>
  <form onsubmit={add}>
    <Field label="Name of the new device"><input bind:value={name} required maxlength="60" /></Field>
    <Button kind="solid" type="submit">Make a token</Button>
  </form>
  {#if token}
    <div class="token">
      <p>Token for {token.name}. It is shown only now.</p>
      <code>{token.token}</code>
    </div>
  {/if}
  <h2>This browser</h2>
  <div class="buttons"><Button icon="sign-out" onclick={() => attempt(session.signOut).then(() => location.reload())}>Sign out</Button></div>
</div>

<style>
  li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 8px 0;
    border-bottom: 1px solid var(--line);
  }
  form {
    display: flex;
    align-items: flex-end;
    gap: 10px;
  }
  form > :global(label) {
    flex: 1;
  }
  .token {
    display: grid;
    gap: 8px;
    padding: 12px 14px;
    border-radius: var(--r-2);
    background: var(--tint);
  }
  code {
    font: var(--t-2) var(--mono);
    overflow-wrap: anywhere;
    user-select: all;
  }
</style>
