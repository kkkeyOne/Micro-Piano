<script lang="ts">
  let { checked, onchange, id, label }: { checked: boolean; onchange: (v: boolean) => void; id?: string; label?: string } = $props()
</script>

<button type="button" role="switch" aria-checked={checked} aria-label={label} {id} class:on={checked} onclick={() => onchange(!checked)}>
  <span class="knob"></span>
</button>

<style>
  button {
    position: relative;
    width: 38px;
    height: 22px;
    flex: none;
    border-radius: 22px;
    border: 1px solid var(--line-strong);
    background: var(--surface-3);
    padding: 0;
    transition:
      background 0.18s var(--ease),
      border-color 0.18s var(--ease);
  }
  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 16px;
    height: 16px;
    border-radius: 50%;
    background: var(--muted);
    transition:
      transform 0.18s var(--ease),
      background 0.18s var(--ease);
  }
  .on {
    background: var(--accent);
    border-color: var(--accent);
  }
  .on .knob {
    transform: translateX(16px);
    background: var(--accent-ink);
  }
</style>
