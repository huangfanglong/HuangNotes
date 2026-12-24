<script lang="ts">
  import { question } from './ask.svelte';
  import Button from './Button.svelte';
  import Dialog from './Dialog.svelte';
  import Field from './Field.svelte';

  let value = $state('');
  $effect(() => {
    value = question.now?.value ?? '';
  });

  function answer(text: string | null) {
    const asked = question.now;
    question.now = null;
    asked?.resolve(text);
  }
</script>

{#if question.now}
  {const asked = $derived(question.now)}
  <Dialog title={asked.title} width={420} onclose={() => answer(null)}>
    <form
      id="answer"
      onsubmit={(e) => {
        e.preventDefault();
        answer(value);
      }}
    >
      {#if asked.text}<p>{asked.text}</p>{/if}
      {#if asked.value !== undefined}
        <Field label={asked.label ?? asked.title} hideLabel={!asked.label}>
          <!-- svelte-ignore a11y_autofocus -->
          <input bind:value type={asked.secret ? 'password' : 'text'} autofocus autocomplete="off" />
        </Field>
      {/if}
    </form>
    {#snippet actions()}
      <Button onclick={() => answer(null)}>Cancel</Button>
      <Button kind={asked.danger ? 'danger' : 'solid'} type="submit" form="answer">{asked.action}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  form {
    display: grid;
    gap: 14px;
  }
  p {
    max-width: 56ch;
    color: var(--ink-2);
    text-wrap: pretty;
  }
</style>
