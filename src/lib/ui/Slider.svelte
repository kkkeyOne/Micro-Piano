<script lang="ts">
  let {
    value,
    min = 0,
    max = 1,
    step = 0.01,
    onchange,
    id,
    format,
  }: { value: number; min?: number; max?: number; step?: number; onchange: (v: number) => void; id?: string; format?: (v: number) => string } = $props()
  const pct = $derived(((value - min) / (max - min)) * 100)
</script>

<div class="slider">
  <input {id} type="range" {min} {max} {step} {value} style="--p: {pct}%" oninput={(e) => onchange(parseFloat((e.target as HTMLInputElement).value))} />
  {#if format}<span class="v mono">{format(value)}</span>{/if}
</div>

<style>
  .slider {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
  }
  input {
    flex: 1;
    appearance: none;
    height: 4px;
    border-radius: 4px;
    background: linear-gradient(to right, var(--accent) var(--p), var(--surface-3) var(--p));
    outline: none;
    min-width: 80px;
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--text);
    border: 3px solid var(--surface);
    box-shadow: 0 0 0 1px var(--line-strong);
    cursor: grab;
  }
  .v {
    min-width: 46px;
    text-align: right;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
</style>
