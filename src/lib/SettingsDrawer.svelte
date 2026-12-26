<script lang="ts">
  import { fade } from 'svelte/transition'
  import { cubicOut } from 'svelte/easing'
  import { app } from './state.svelte'
  import { api } from './api'
  import { t } from './i18n.svelte'
  import type { SettingsSection } from './types'
  import Icon from './ui/Icon.svelte'
  import AppSettings from './panels/AppSettings.svelte'
  import LookSettings from './panels/LookSettings.svelte'
  import MicSettings from './panels/MicSettings.svelte'
  import MicCheck from './panels/MicCheck.svelte'
  import BindsSettings from './panels/BindsSettings.svelte'
  import StorageSettings from './panels/StorageSettings.svelte'
  import InstrumentsView from './views/InstrumentsView.svelte'

  let { onLibraryChanged }: { onLibraryChanged: () => void } = $props()

  const sections = $derived<{ id: SettingsSection; label: string; icon: string; sub: string }[]>([
    { id: 'general', label: t('set.sec.general'), icon: 'sliders', sub: t('set.sec.general.sub') },
    { id: 'look', label: t('set.sec.look'), icon: 'sparkle', sub: t('set.sec.look.sub') },
    { id: 'mic', label: t('set.sec.mic'), icon: 'mic', sub: t('set.sec.mic.sub') },
    { id: 'instruments', label: t('set.sec.instruments'), icon: 'wave', sub: t('set.sec.instruments.sub') },
    { id: 'binds', label: t('set.sec.binds'), icon: 'keyboard', sub: t('set.sec.binds.sub') },
    { id: 'storage', label: t('set.sec.storage'), icon: 'storage', sub: t('set.sec.storage.sub') },
  ])
  const cur = $derived(sections.find((s) => s.id === app.settingsSection) ?? sections[0])
  // calibration needs the room for its keyboard: the drawer stretches while it runs
  const calibrating = $derived(app.settingsSection === 'instruments' && !!app.calib && app.calib.state !== 'cancelled')
  const wide = $derived(app.settingsWide || calibrating)

  function close() {
    app.settingsOpen = false
    app.hotkeysSuspended = false
    api.hotkeysSuspend(false)
  }
  function pick(id: SettingsSection) {
    app.settingsSection = id
    body?.scrollTo({ top: 0 })
  }
  function openFeedback() {
    api.openUrl('https://github.com/kkkeyOne/Micro-Piano/issues/new/choose').catch(() => {})
  }

  let body: HTMLDivElement | undefined = $state()
  let drawer: HTMLElement | undefined = $state()

  // ---- the edge handle: drag left to close, right to stretch over the whole window
  // (only the handle drags; a press must start on it and the button must stay down)
  let dragX = $state(0)
  let dragW = $state<number | null>(null)
  let dragging = $state(false)
  type Drag = { id: number; x: number; dx: number; baseW: number; minW: number; maxW: number; lastX: number; lastT: number; v: number }
  let drag: Drag | null = null
  const CLOSE_AT = 100
  const GROW_AT = 120
  const FLICK = 0.6 // px/ms

  function onDown(e: PointerEvent) {
    if (e.button !== 0 || calibrating || !drawer) return
    e.preventDefault()
    e.stopPropagation()
    const parentW = drawer.parentElement?.clientWidth ?? window.innerWidth
    const maxW = parentW - 20
    drag = {
      id: e.pointerId,
      x: e.clientX,
      dx: 0,
      baseW: drawer.getBoundingClientRect().width,
      minW: Math.min(maxW, Math.max(560, Math.min(900, parentW * 0.46))),
      maxW,
      lastX: e.clientX,
      lastT: performance.now(),
      v: 0,
    }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    dragging = true
  }
  function onMove(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.id) return
    // the button was released somewhere we didn't hear about: stop, don't follow the mouse
    if (!(e.buttons & 1)) {
      finish(false)
      return
    }
    const dx = e.clientX - drag.x
    drag.dx = dx
    const now = performance.now()
    const dt = now - drag.lastT
    if (dt > 0) {
      drag.v = 0.6 * drag.v + 0.4 * ((e.clientX - drag.lastX) / dt)
      drag.lastX = e.clientX
      drag.lastT = now
    }
    const canGrow = drag.baseW < drag.maxW - 4
    if (wide) {
      // full window: pulling left shrinks it back to the side panel
      dragX = 0
      dragW = Math.max(drag.minW, drag.baseW + Math.min(0, dx))
    } else if (dx >= 0) {
      dragX = 0
      dragW = canGrow ? Math.min(drag.maxW, drag.baseW + dx) : null
    } else {
      dragW = null
      dragX = dx
    }
  }
  function onUp(e: PointerEvent) {
    if (!drag || e.pointerId !== drag.id) return
    finish(true)
  }
  function onCancel() {
    finish(false)
  }
  function finish(commit: boolean) {
    const d = drag
    // lostpointercapture follows every pointerup: nothing left to do then
    if (!d) return
    drag = null
    dragging = false
    if (commit) {
      const left = d.dx < -CLOSE_AT || (d.v < -FLICK && d.dx < -20)
      const right = d.dx > GROW_AT || (d.v > FLICK && d.dx > 20)
      if (wide) {
        if (d.dx < -GROW_AT || (d.v < -FLICK && d.dx < -20)) app.setSettingsWide(false)
      } else if (left) {
        // slides out from where it was let go (dragX stays for the outro)
        dragW = null
        close()
        return
      } else if (right && d.baseW < d.maxW - 4) {
        app.setSettingsWide(true)
      }
    }
    dragX = 0
    dragW = null
  }
  function onHandleKey(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') {
      e.preventDefault()
      if (wide && !calibrating) app.setSettingsWide(false)
      else close()
    } else if (e.key === 'ArrowRight' && !wide) {
      e.preventDefault()
      app.setSettingsWide(true)
    }
  }
  // a fresh drawer never starts "grabbed"
  $effect(() => {
    if (app.settingsOpen) {
      drag = null
      dragging = false
    }
  })

  function onKey(e: KeyboardEvent) {
    if (e.key === 'Escape' && !e.defaultPrevented) close()
  }

  // slide in from the left; slide out from wherever the hand let it go
  // (separate in/out: a two-way `transition:` is set up once and would ignore the drag offset)
  function slide(from: number) {
    return {
      duration: 240,
      easing: cubicOut,
      css: (t: number) => `transform: translateX(calc(${(t - 1) * 104}% + ${from * t}px)); opacity: ${0.4 + 0.6 * t}`,
    }
  }
  const slideIn = (_node: Element) => slide(0)
  const slideOut = (_node: Element) => slide(dragX)
  const scrimFade = $derived(dragX < 0 && drawer ? Math.max(0, 1 + dragX / drawer.getBoundingClientRect().width) : 1)
</script>

<svelte:window onkeydown={onKey} />

{#if app.settingsOpen}
  <div class="scrim" class:solid={wide} style:opacity={scrimFade < 1 ? scrimFade : undefined} transition:fade={{ duration: 180 }} onpointerdown={close} aria-hidden="true"></div>
  <aside
    bind:this={drawer}
    class="drawer"
    class:wide
    class:dragging
    style:transform={dragX ? `translateX(${dragX}px)` : undefined}
    style:width={dragW !== null ? `${dragW}px` : undefined}
    in:slideIn
    out:slideOut
    onoutroend={() => (dragX = 0)}
    aria-label={t('set.title')}
  >
    <div class="panel">
      <nav class="side" aria-label={t('set.nav_aria')}>
        <div class="side-title">{t('set.title')}</div>
        {#each sections as s (s.id)}
          <button type="button" class="nav" class:on={app.settingsSection === s.id} aria-current={app.settingsSection === s.id ? 'page' : undefined} onclick={() => pick(s.id)}>
            <Icon name={s.icon} size={17} />
            <span>{s.label}</span>
          </button>
        {/each}
        <div class="side-foot">
          <button type="button" class="nav feedback" title={t('set.feedback_title')} onclick={openFeedback}>
            <Icon name="feedback" size={16} />
            <span class="fb-lbl">{t('set.feedback')}</span>
            <span class="fb-ext"><Icon name="ext" size={13} stroke={2} /></span>
          </button>
        </div>
      </nav>

      <section class="main">
        <header class="head">
          <div class="ttl">
            <h2>{cur.label}</h2>
            <p>{cur.sub}</p>
          </div>
          <div class="acts">
            <button
              type="button"
              class="act"
              onclick={() => app.setSettingsWide(!app.settingsWide)}
              disabled={calibrating}
              title={calibrating ? t('set.calibrating_wide') : wide ? t('set.shrink') : t('set.expand')}
              aria-label={wide ? t('set.shrink') : t('set.expand')}><Icon name={wide ? 'shrink' : 'expand'} size={17} /></button
            >
            <button type="button" class="act" onclick={close} title={t('set.close_title')} aria-label={t('set.close_aria')}><Icon name="close" size={17} /></button>
          </div>
        </header>

        <div class="body" class:flush={app.settingsSection === 'instruments'} bind:this={body}>
          {#if app.settingsSection === 'general'}
            <div class="narrow"><AppSettings {onLibraryChanged} /></div>
          {:else if app.settingsSection === 'look'}
            <div class="narrow"><LookSettings /></div>
          {:else if app.settingsSection === 'mic'}
            <div class="narrow">
              <MicCheck />
              <MicSettings onCalibrate={() => pick('instruments')} />
            </div>
          {:else if app.settingsSection === 'instruments'}
            <InstrumentsView embedded />
          {:else if app.settingsSection === 'binds'}
            <div class="narrow"><BindsSettings /></div>
          {:else}
            <div class="narrow"><StorageSettings /></div>
          {/if}
        </div>
        <footer class="ver">Micro-Piano {app.version}</footer>
      </section>
    </div>

    {#if !calibrating}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="handle"
        class:active={dragging}
        role="separator"
        aria-orientation="vertical"
        aria-label={wide ? t('set.handle_wide_aria') : t('set.handle_narrow_aria')}
        title={wide ? t('set.handle_wide_title') : t('set.handle_narrow_title')}
        tabindex="0"
        onpointerdown={onDown}
        onpointermove={onMove}
        onpointerup={onUp}
        onpointercancel={onCancel}
        onlostpointercapture={onCancel}
        onkeydown={onHandleKey}
      ></div>
    {/if}
  </aside>
{/if}

<style>
  .scrim {
    position: absolute;
    inset: 0;
    z-index: 30;
    background: rgb(0 0 0 / 0.34);
  }
  :global([data-theme='light']) .scrim {
    background: rgb(20 22 30 / 0.18);
  }
  .scrim.solid {
    background: var(--bg);
  }
  .drawer {
    position: absolute;
    z-index: 31;
    top: 10px;
    bottom: 10px;
    left: 10px;
    width: clamp(560px, 46%, 900px);
    max-width: calc(100% - 20px);
    transition:
      width 0.28s var(--ease),
      transform 0.22s var(--ease);
  }
  .panel {
    height: 100%;
    display: grid;
    grid-template-columns: 188px minmax(0, 1fr);
    background: var(--bg);
    border: 1px solid var(--line-strong);
    border-radius: 16px;
    box-shadow:
      0 24px 60px rgb(0 0 0 / 0.45),
      0 2px 8px rgb(0 0 0 / 0.25);
    overflow: hidden;
  }
  .drawer.dragging {
    transition: none;
    user-select: none;
  }
  /* grab strip on the free (right) edge, outside the panel so it never covers its
     scrollbar; the system ↔ cursor says it can be pulled */
  .handle {
    position: absolute;
    top: 16px;
    bottom: 16px;
    right: -9px;
    width: 14px;
    cursor: ew-resize;
    touch-action: none;
    outline: none;
    z-index: 2;
  }
  .drawer.wide .handle {
    right: -8px;
  }
  .handle::before {
    content: '';
    position: absolute;
    top: 0;
    bottom: 0;
    left: 7px;
    width: 2px;
    border-radius: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 0.15s var(--ease);
  }
  .handle.active::before,
  .handle:focus-visible::before {
    opacity: 0.6;
  }
  .handle:hover::before {
    opacity: 0.3;
  }
  .drawer.wide {
    width: calc(100% - 20px);
  }
  /* narrow windows: a side panel would leave no room for either half */
  @media (max-width: 1000px) {
    .drawer {
      width: calc(100% - 20px);
    }
  }
  .side {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px 10px 12px;
    background: var(--surface);
    border-right: 1px solid var(--line);
    min-height: 0;
    overflow-y: auto;
  }
  .side-title {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-lg);
    padding: 2px 10px 14px;
  }
  .nav {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 560;
    text-align: left;
    white-space: nowrap;
    position: relative;
    transition:
      background 0.15s var(--ease),
      color 0.15s var(--ease);
  }
  .nav:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .nav.on {
    background: var(--surface-2);
    color: var(--text);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .nav.on::before {
    content: '';
    position: absolute;
    left: -10px;
    top: 10px;
    bottom: 10px;
    width: 3px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }
  .nav.on :global(svg) {
    color: var(--accent);
  }
  .side-foot {
    margin-top: auto;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .feedback {
    width: 100%;
    height: 36px;
    color: var(--faint);
    font-size: var(--fs-xs);
    font-weight: 540;
  }
  .feedback:hover {
    color: var(--text);
  }
  .fb-lbl {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fb-ext {
    display: inline-grid;
    opacity: 0.45;
    transition: opacity 0.15s var(--ease);
  }
  .feedback:hover .fb-ext {
    opacity: 0.9;
  }
  .ver {
    flex: none;
    padding: 6px 16px 8px;
    text-align: right;
    font-size: var(--fs-xs);
    color: var(--faint);
    opacity: 0.8;
    user-select: none;
    border-top: 1px solid var(--line);
  }
  .main {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    container-type: inline-size;
  }
  .head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 16px 14px 12px 24px;
    border-bottom: 1px solid var(--line);
  }
  .ttl {
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-xl);
    letter-spacing: -0.01em;
  }
  .ttl p {
    margin: 3px 0 0;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .acts {
    display: flex;
    gap: 4px;
    flex: none;
  }
  .act {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border: 0;
    border-radius: 9px;
    background: none;
    color: var(--muted);
  }
  .act:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text);
  }
  .act:disabled {
    opacity: 0.35;
  }
  .body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 16px 24px 24px;
    container-type: inline-size;
  }
  .body.flush {
    padding: 0;
  }
  .narrow {
    max-width: 680px;
  }
  @container (max-width: 520px) {
    .head {
      padding-left: 18px;
    }
  }
</style>
