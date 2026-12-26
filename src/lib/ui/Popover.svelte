<script lang="ts">
  import type { Snippet } from 'svelte'
  import { fly } from 'svelte/transition'

  let {
    anchor,
    onclose,
    children,
    width = 380,
    align = 'left',
    title,
  }: { anchor: HTMLElement | null; onclose: () => void; children: Snippet; width?: number; align?: 'left' | 'right'; title?: string } = $props()

  let panel: HTMLDivElement | undefined = $state()
  let pos = $state({ top: 0, left: 0 })

  function place() {
    if (!anchor) return
    const r = anchor.getBoundingClientRect()
    const vw = window.innerWidth
    let left = align === 'left' ? r.left : r.right - width
    left = Math.max(10, Math.min(left, vw - width - 10))
    pos = { top: r.bottom + 8, left }
  }

  $effect(() => {
    place()
    const onDown = (e: PointerEvent) => {
      const t = e.target as Node
      if (panel?.contains(t) || anchor?.contains(t)) return
      onclose()
    }
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && onclose()
    window.addEventListener('pointerdown', onDown, true)
    window.addEventListener('keydown', onKey)
    window.addEventListener('resize', place)
    return () => {
      window.removeEventListener('pointerdown', onDown, true)
      window.removeEventListener('keydown', onKey)
      window.removeEventListener('resize', place)
    }
  })
</script>

<div bind:this={panel} class="pop" style="top:{pos.top}px;left:{pos.left}px;width:{width}px" transition:fly={{ y: -6, duration: 160 }} role="dialog" aria-label={title}>
  {#if title}<div class="head">{title}</div>{/if}
  <div class="body">{@render children()}</div>
</div>

<style>
  .pop {
    position: fixed;
    z-index: 50;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow);
    max-height: calc(100vh - 80px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .head {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 14px 18px 4px;
  }
  .body {
    padding: 8px 18px 16px;
    overflow-y: auto;
  }
</style>
