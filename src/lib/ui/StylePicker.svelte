<script lang="ts" module>
  import { t } from '../i18n.svelte'
  import type { Visual } from '../types'

  export const STYLE_IDS: Visual['style'][] = ['neon', 'trail', 'simple']

  export function styleName(id: Visual['style']): string {
    return t(`style.${id}`)
  }

  export function styleSub(id: Visual['style']): string {
    return t(`style.${id}.sub`)
  }
</script>

<script lang="ts">
  // Dropdown for the note style. Resting on a name for a second opens a live preview next to the list.
  import { fade } from 'svelte/transition'
  import StylePreview from './StylePreview.svelte'

  let { value, onchange, id }: { value: Visual['style']; onchange: (v: Visual['style']) => void; id?: string } = $props()

  const PREVIEW_W = 220
  const PREVIEW_H = 300
  const DELAY = 1000

  let open = $state(false)
  let btn: HTMLButtonElement
  let list: HTMLDivElement | undefined = $state()
  let pos = $state({ top: 0, left: 0, width: 0 })
  let preview = $state<{ style: Visual['style']; top: number; left: number } | null>(null)
  let timer: number | undefined

  function place() {
    const r = btn.getBoundingClientRect()
    pos = { top: r.bottom + 4, left: r.left, width: Math.max(r.width, 260) }
  }
  function toggle() {
    if (open) return close()
    place()
    open = true
  }
  function close() {
    open = false
    clearTimeout(timer)
    preview = null
  }
  function choose(s: Visual['style']) {
    onchange(s)
    close()
    btn.focus()
  }
  function previewAt(s: Visual['style'], item: HTMLElement) {
    const r = item.getBoundingClientRect()
    const right = pos.left + pos.width + 10
    const left = right + PREVIEW_W <= window.innerWidth - 8 ? right : Math.max(8, pos.left - PREVIEW_W - 10)
    const top = Math.max(8, Math.min(r.top + r.height / 2 - PREVIEW_H / 2, window.innerHeight - PREVIEW_H - 8))
    preview = { style: s, top, left }
  }
  function enter(s: Visual['style'], e: Event) {
    const item = e.currentTarget as HTMLElement
    clearTimeout(timer)
    // once a preview is up, moving to another name swaps it at once
    if (preview) previewAt(s, item)
    else timer = window.setTimeout(() => previewAt(s, item), DELAY)
  }

  $effect(() => {
    if (!open) return
    const onDown = (e: PointerEvent) => {
      const tNode = e.target as Node
      if (list?.contains(tNode) || btn.contains(tNode)) return
      close()
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return
      // only the list closes, not the whole settings drawer
      e.stopPropagation()
      e.preventDefault()
      close()
      btn.focus()
    }
    const onScroll = (e: Event) => {
      if (list?.contains(e.target as Node)) return
      close()
    }
    window.addEventListener('pointerdown', onDown, true)
    window.addEventListener('keydown', onKey, true)
    window.addEventListener('resize', close)
    window.addEventListener('scroll', onScroll, true)
    return () => {
      window.removeEventListener('pointerdown', onDown, true)
      window.removeEventListener('keydown', onKey, true)
      window.removeEventListener('resize', close)
      window.removeEventListener('scroll', onScroll, true)
    }
  })
</script>

<button bind:this={btn} type="button" class="sel" class:open {id} aria-haspopup="listbox" aria-expanded={open} onclick={toggle}>
  <span class="name">{styleName(value)}</span>
  <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
</button>

{#if open}
  <div
    bind:this={list}
    class="list"
    role="listbox"
    tabindex="-1"
    aria-label={t('look.style_group')}
    style:top="{pos.top}px"
    style:left="{pos.left}px"
    style:width="{pos.width}px"
    transition:fade={{ duration: 100 }}
    onpointerleave={() => {
      clearTimeout(timer)
      preview = null
    }}
  >
    {#each STYLE_IDS as sid (sid)}
      <button type="button" role="option" aria-selected={sid === value} class="opt" class:on={sid === value} onpointerenter={(e) => enter(sid, e)} onfocus={(e) => enter(sid, e)} onclick={() => choose(sid)}>
        <span class="on-mark" aria-hidden="true">{sid === value ? '✓' : ''}</span>
        <span class="txt">
          <span class="oname">{styleName(sid)}</span>
          <span class="osub">{styleSub(sid)}</span>
        </span>
      </button>
    {/each}
    <div class="tip">{t('style.preview_tip')}</div>
  </div>
  {#if preview}
    {#key preview.style}
      <div class="preview" style:top="{preview.top}px" style:left="{preview.left}px" style:width="{PREVIEW_W}px" style:height="{PREVIEW_H}px" transition:fade={{ duration: 120 }}>
        <StylePreview style={preview.style} />
        <span class="pname">{styleName(preview.style)}</span>
      </div>
    {/key}
  {/if}
{/if}

<style>
  .sel {
    position: relative;
    width: 100%;
    display: flex;
    align-items: center;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 7px 30px 7px 10px;
    font-size: var(--fs-sm);
    color: var(--text);
    text-align: left;
  }
  .sel:hover,
  .sel.open {
    border-color: var(--line-strong);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .sel svg {
    position: absolute;
    right: 10px;
    top: 50%;
    translate: 0 -50%;
    color: var(--muted);
    pointer-events: none;
    transition: rotate 0.15s var(--ease);
  }
  .sel.open svg {
    rotate: 180deg;
  }
  .list {
    position: fixed;
    z-index: 60;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: 10px;
    box-shadow: 0 14px 40px rgba(0, 0, 0, 0.45);
  }
  .opt {
    width: 100%;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding: 7px 10px 7px 6px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--text);
    text-align: left;
  }
  .opt:hover,
  .opt:focus-visible {
    background: var(--surface-2);
    outline: none;
  }
  .on-mark {
    width: 16px;
    flex: none;
    color: var(--accent);
    font-size: var(--fs-sm);
    line-height: 1.35;
    text-align: center;
  }
  .txt {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .oname {
    font-size: var(--fs-sm);
    font-weight: 600;
  }
  .opt.on .oname {
    color: var(--accent);
  }
  .osub {
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .tip {
    font-size: var(--fs-xs);
    color: var(--faint);
    padding: 6px 10px 4px;
    border-top: 1px solid var(--line);
    margin-top: 4px;
  }
  .preview {
    position: fixed;
    z-index: 61;
    border-radius: 12px;
    overflow: hidden;
    border: 1px solid var(--line-strong);
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.55);
    pointer-events: none;
  }
  .pname {
    position: absolute;
    left: 10px;
    top: 8px;
    font-size: var(--fs-xs);
    font-weight: 650;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: rgba(255, 255, 255, 0.85);
    text-shadow: 0 1px 4px rgba(0, 0, 0, 0.8);
  }
</style>
