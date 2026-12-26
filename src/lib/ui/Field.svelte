<script lang="ts">
  import type { Snippet } from 'svelte'
  let { label, hint, children, for: forId, stack = false, narrow = false }: { label: string; hint?: string; children: Snippet; for?: string; stack?: boolean; narrow?: boolean } = $props()
</script>

<div class="field" class:stack class:narrow>
  <div class="lab">
    <label for={forId}>{label}</label>
    {#if hint}<span class="hint">{hint}</span>{/if}
  </div>
  <div class="ctl">{@render children()}</div>
</div>

<style>
  .field {
    display: grid;
    grid-template-columns: minmax(120px, 0.9fr) 1.4fr;
    align-items: center;
    gap: 14px;
    padding: 7px 0;
  }
  /* short label, the control takes the rest of the row */
  .field.narrow {
    grid-template-columns: auto 1fr;
  }
  .field.stack {
    grid-template-columns: 1fr;
    gap: 8px;
  }
  .lab {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  label {
    font-size: var(--fs-sm);
    font-weight: 560;
    color: var(--text);
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.35;
  }
  .ctl {
    display: flex;
    justify-content: flex-end;
    min-width: 0;
  }
  .stack .ctl {
    justify-content: flex-start;
  }
</style>
