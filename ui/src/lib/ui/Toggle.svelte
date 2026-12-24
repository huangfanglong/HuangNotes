<script lang="ts">
  interface Props {
    checked: boolean;
    label: string;
    help?: string;
    disabled?: boolean;
    onchange: (on: boolean) => void;
  }
  let { checked, label, help, disabled = false, onchange }: Props = $props();
</script>

<label class={{ disabled }}>
  <span class="text">
    <span>{label}</span>
    {#if help}<span class="help">{help}</span>{/if}
  </span>
  <input type="checkbox" role="switch" {checked} {disabled} onchange={(e) => onchange(e.currentTarget.checked)} />
</label>

<style>
  label {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-height: 34px;
  }
  .disabled {
    opacity: 0.55;
  }
  .text {
    display: grid;
    gap: 2px;
  }
  .help {
    font-size: var(--t-2);
    color: var(--ink-3);
    text-wrap: pretty;
  }
  input {
    appearance: none;
    position: relative;
    width: 34px;
    height: 20px;
    margin: 0;
    flex: none;
    border-radius: 10px;
    background: var(--line-strong);
    transition: background var(--quick);
  }
  input::after {
    content: '';
    position: absolute;
    top: 3px;
    left: 3px;
    width: 14px;
    height: 14px;
    border-radius: 7px;
    background: var(--page);
    transition: translate var(--calm) var(--ease);
  }
  input:checked {
    background: var(--accent);
  }
  input:checked::after {
    translate: 14px 0;
  }
</style>
