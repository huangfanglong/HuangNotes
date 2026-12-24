<script lang="ts">
  import { reason, session } from '../lib/api';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';

  let { ondone }: { ondone: () => void } = $props();
  let password = $state('');
  let problem = $state<string | null>(null);
  let busy = $state(false);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    busy = true;
    problem = null;
    try {
      await session.signIn(password);
      password = '';
      ondone();
    } catch (e) {
      problem = reason(e);
    }
    busy = false;
  }
</script>

<main data-shell>
  <form onsubmit={submit}>
    <h1>HuangNotes</h1>
    <Field label="Password of this server" error={problem}>
      <!-- svelte-ignore a11y_autofocus -->
      <input type="password" bind:value={password} autocomplete="current-password" autofocus required />
    </Field>
    <Button kind="solid" type="submit" {busy}>Sign in</Button>
  </form>
</main>

<style>
  main {
    display: grid;
    place-items: center;
    height: 100%;
    padding: 24px;
    background: var(--side);
  }
  form {
    display: grid;
    gap: 18px;
    width: min(340px, 100%);
    padding: 30px 28px;
    border-radius: var(--r-2);
    border: 1px solid var(--side-line);
    background: var(--page);
  }
  h1 {
    font-size: var(--t-5);
  }
</style>
