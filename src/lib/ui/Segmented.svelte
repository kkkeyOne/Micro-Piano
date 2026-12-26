<script lang="ts" generics="T extends string | number">
  let {
    options,
    value,
    onchange,
    size = 'md',
    id,
  }: { options: { value: T; label: string; hint?: string; disabled?: boolean }[]; value: T; onchange: (v: T) => void; size?: 'sm' | 'md'; id?: string } = $props()
</script>

<div class="seg {size}" role="radiogroup" {id}>
  {#each options as o (o.value)}
    <button type="button" role="radio" aria-checked={o.value === value} class:on={o.value === value} title={o.hint} disabled={o.disabled} onclick={() => onchange(o.value)}>
      {o.label}
    </button>
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    background: var(--surface-3);
    border: 1px solid var(--line);
    border-radius: 9px;
  }
  button:disabled {
    opacity: 0.4;
    cursor: not-allowed;
  }
  button {
    border: 0;
    background: transparent;
    color: var(--muted);
    padding: 6px 12px;
    border-radius: 6px;
    font-size: var(--fs-sm);
    font-weight: 550;
    white-space: nowrap;
    transition:
      background 0.15s var(--ease),
      color 0.15s var(--ease);
  }
  .sm button {
    padding: 4px 9px;
    font-size: var(--fs-xs);
  }
  button:hover {
    color: var(--text);
  }
  button.on {
    background: var(--surface);
    color: var(--text);
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.25),
      inset 0 0 0 1px var(--line-strong);
  }
</style>
