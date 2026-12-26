<script lang="ts" generics="T extends string">
  import Icon from './Icon.svelte'
  let { options, value, onchange }: { options: { value: T; title: string; text: string; icon: string }[]; value: T; onchange: (v: T) => void } = $props()
</script>

<div class="cards" role="radiogroup">
  {#each options as o (o.value)}
    <button type="button" role="radio" aria-checked={o.value === value} class:on={o.value === value} onclick={() => onchange(o.value)}>
      <span class="ic"><Icon name={o.icon} size={17} /></span>
      <span class="tx">
        <span class="t">{o.title}</span>
        <span class="d">{o.text}</span>
      </span>
    </button>
  {/each}
</div>

<style>
  .cards {
    display: grid;
    gap: 6px;
    margin-bottom: 10px;
  }
  button {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    text-align: left;
    padding: 10px 12px;
    border-radius: 11px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    transition:
      border-color 0.15s var(--ease),
      background 0.15s var(--ease);
  }
  button:hover {
    border-color: var(--line-strong);
  }
  button.on {
    border-color: color-mix(in srgb, var(--accent) 70%, transparent);
    background: color-mix(in srgb, var(--accent) 9%, var(--surface-2));
  }
  .ic {
    flex: none;
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    background: var(--surface-3);
    color: var(--muted);
  }
  .on .ic {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .tx {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .t {
    font-weight: 620;
    font-size: var(--fs-md);
  }
  .d {
    font-size: var(--fs-xs);
    color: var(--muted);
    line-height: 1.4;
  }
</style>
