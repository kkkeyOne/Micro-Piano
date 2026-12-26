<script lang="ts">
  let {
    value,
    options,
    onchange,
    id,
    placeholder,
  }: { value: string | null; options: { value: string; label: string }[]; onchange: (v: string | null) => void; id?: string; placeholder?: string } = $props()
</script>

<div class="sel">
  <select {id} title={options.find((o) => o.value === value)?.label ?? placeholder ?? ''} value={value ?? ''} onchange={(e) => onchange((e.target as HTMLSelectElement).value || null)}>
    {#if placeholder}<option value="">{placeholder}</option>{/if}
    {#each options as o (o.value)}
      <option value={o.value}>{o.label}</option>
    {/each}
  </select>
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
</div>

<style>
  .sel {
    position: relative;
    width: 100%;
  }
  select {
    width: 100%;
    appearance: none;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 7px 30px 7px 10px;
    font-size: var(--fs-sm);
    text-overflow: ellipsis;
  }
  select:hover {
    border-color: var(--line-strong);
  }
  option {
    background: var(--surface);
    color: var(--text);
  }
  svg {
    position: absolute;
    right: 10px;
    top: 50%;
    translate: 0 -50%;
    color: var(--muted);
    pointer-events: none;
  }
</style>
