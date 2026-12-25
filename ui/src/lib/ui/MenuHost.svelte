<script lang="ts">
  import { tick } from 'svelte';
  import Icon from './Icon.svelte';
  import { closeMenu, menu, type MenuEntry, type MenuItem } from './menu.svelte';
  import { keys } from './tip.svelte';

  let box = $state<HTMLElement>();
  let path = $state<MenuItem[]>([]);
  let left = $state(0);
  let top = $state(0);

  const entries = $derived<MenuEntry[]>(path.at(-1)?.items ?? menu.entries);

  $effect(() => {
    if (!menu.open) {
      path = [];
      return;
    }
    void entries;
    void tick().then(() => {
      if (!box) return;
      const { width, height } = box.getBoundingClientRect();
      left = Math.max(8, Math.min(menu.right ? menu.x - width : menu.x, innerWidth - width - 8));
      top = menu.y + height > innerHeight - 8 ? Math.max(8, innerHeight - height - 8) : menu.y;
      buttons()[0]?.focus({ preventScroll: true });
    });
  });

  function buttons(): HTMLButtonElement[] {
    return [...(box?.querySelectorAll('button:not(:disabled)') ?? [])] as HTMLButtonElement[];
  }

  function choose(item: MenuItem) {
    if (item.items) {
      path = [...path, item];
      return;
    }
    closeMenu();
    void item.run?.();
  }

  function onkeydown(event: KeyboardEvent) {
    const all = buttons();
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const move = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: -1 }[event.key];
    if (move !== undefined) {
      event.preventDefault();
      all.at(move % all.length)?.focus();
    } else if (event.key === 'Escape' || event.key === 'Tab') {
      event.preventDefault();
      closeMenu();
    } else if (event.key === 'ArrowLeft' && path.length) {
      path = path.slice(0, -1);
    } else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey) {
      const next = [...all.slice(at + 1), ...all].find((b) =>
        b.textContent?.trim().toLowerCase().startsWith(event.key.toLowerCase()),
      );
      next?.focus();
    }
    event.stopPropagation();
  }
</script>

{#if menu.open}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="behind"
    data-over
    onpointerdown={closeMenu}
    oncontextmenu={(e) => {
      e.preventDefault();
      closeMenu();
    }}
  ></div>
  <div bind:this={box} class="menu" role="menu" tabindex="-1" style:left="{left}px" style:top="{top}px" {onkeydown}>
    {#if path.length}
      <button type="button" role="menuitem" class="up" onclick={() => (path = path.slice(0, -1))}>
        <Icon name="caret-left" size={15} /><span>{path.at(-1)!.label}</span>
      </button>
      <hr />
    {/if}
    {#each entries as entry, i (i)}
      {#if entry === 'line'}
        <hr />
      {:else if 'heading' in entry}
        <p>{entry.heading}</p>
      {:else}
        <button
          type="button"
          role={entry.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
          aria-checked={entry.checked}
          disabled={entry.disabled}
          class={{ danger: entry.danger }}
          onclick={() => choose(entry)}
          onpointermove={(e) => e.currentTarget.focus({ preventScroll: true })}
        >
          <span class="icon">
            {#if entry.checked}<Icon name="check" size={16} />{:else if entry.icon}<Icon name={entry.icon} size={16} />{/if}
          </span>
          <span class="label">{entry.label}</span>
          {#if entry.shortcut}<kbd>{keys(entry.shortcut)}</kbd>{/if}
          {#if entry.items}<Icon name="caret-right" size={13} />{/if}
        </button>
      {/if}
    {/each}
  </div>
{/if}

<style>
  .behind {
    position: fixed;
    inset: 0;
    z-index: 90;
  }
  .menu {
    position: fixed;
    z-index: 91;
    min-width: 208px;
    max-width: 340px;
    max-height: calc(100vh - 16px);
    overflow-y: auto;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--r-3);
    background: var(--page);
    box-shadow: var(--shadow);
    animation: appear var(--quick) var(--ease);
  }
  @keyframes appear {
    from {
      opacity: 0;
      translate: 0 -3px;
    }
  }
  button {
    display: flex;
    align-items: center;
    gap: 9px;
    width: 100%;
    min-height: 30px;
    padding: 3px 9px 3px 7px;
    border-radius: var(--r-2);
    text-align: left;
  }
  button:focus {
    outline: none;
    background: var(--tint);
  }
  button:disabled {
    opacity: 0.45;
  }
  .danger {
    color: var(--bad);
  }
  .danger:focus {
    background: var(--bad-tint);
  }
  .icon {
    width: 16px;
    color: var(--ink-2);
  }
  .danger .icon {
    color: inherit;
  }
  .label {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .up {
    font-weight: 600;
  }
  kbd {
    font: inherit;
    font-size: var(--t-1);
    color: var(--ink-3);
  }
  hr {
    margin: 4px 8px;
    border: 0;
    border-top: 1px solid var(--line);
  }
  p {
    padding: 7px 9px 3px;
    font-size: var(--t-1);
    font-weight: 600;
    color: var(--ink-3);
  }
</style>
