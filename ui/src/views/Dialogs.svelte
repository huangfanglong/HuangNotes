<script lang="ts">
  import { dialogs } from '../lib/ui/dialogs.svelte';
  import ExportDialog from './dialogs/ExportDialog.svelte';
  import IconDialog from './dialogs/IconDialog.svelte';
  import ImportDialog from './dialogs/ImportDialog.svelte';
  import NewBookDialog from './dialogs/NewBookDialog.svelte';
  import PickNote from './dialogs/PickNote.svelte';
  import UnlockDialog from './dialogs/UnlockDialog.svelte';

  const close = () => (dialogs.open = null);
</script>

<!-- A dialog closes first and then goes on, so what it was opened with stays as it was. -->
{#key dialogs.open}
  {const open = dialogs.open}
  {#if open?.name === 'newBook'}<NewBookDialog parent={open.parent} after={open.after} onclose={close} />
  {:else if open?.name === 'import'}<ImportDialog parent={open.parent} onclose={close} />
  {:else if open?.name === 'export'}<ExportDialog id={open.id} onclose={close} />
  {:else if open?.name === 'unlock'}<UnlockDialog then={open.then} onclose={close} />
  {:else if open?.name === 'pick'}<PickNote title={open.title} action={open.action} without={open.without} done={open.done} onclose={close} />
  {:else if open}<IconDialog now={open.now} done={open.done} onclose={close} />{/if}
{/key}
