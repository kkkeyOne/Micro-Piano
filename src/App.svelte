<script lang="ts">
  import { onMount } from 'svelte'
  import { fly } from 'svelte/transition'
  import { app } from './lib/state.svelte'
  import { api, inTauri } from './lib/api'
  import { matchHotkeyEvent } from './lib/hotkey'
  import { currentLang, t } from './lib/i18n.svelte'
  import TitleBar from './lib/TitleBar.svelte'
  import LearnView from './lib/views/LearnView.svelte'
  import QwertyView from './lib/views/QwertyView.svelte'
  import MidiView from './lib/views/MidiView.svelte'
  import SettingsDrawer from './lib/SettingsDrawer.svelte'
  import QuickVolume from './lib/ui/QuickVolume.svelte'

  let libRef: { rescan: () => Promise<void> } | undefined = $state()

  // ------------------------------------------------ drag & drop of MIDI files
  // onto the song list: copied into the MIDI folder and opened; anywhere else: just opened
  let drop = $state<{ lib: boolean; ok: boolean } | null>(null)
  const isMidi = (p: string) => /\.midi?$/i.test(p)
  function overLibrary(x: number, y: number) {
    const el = document.elementFromPoint(x, y)
    return !!el?.closest('.lib') && app.config.tab === 'learn'
  }
  async function dropped(paths: string[], x: number, y: number) {
    const midi = paths.filter(isMidi)
    if (!midi.length) {
      app.notify(t('app.not_midi'), 'error')
      return
    }
    if (overLibrary(x, y)) {
      const dir = app.config.library_dirs[0]
      if (dir && !(app.config.trusted_dirs ?? []).includes(dir)) {
        ask = { paths: midi, dir, trust: false }
        return
      }
      await importAll(midi)
    } else {
      if (app.config.tab !== 'learn') app.update((c) => (c.tab = 'learn'))
      app.pendingSong = midi[0]
    }
  }

  // «add to the folder?» — with «don't ask again for this folder»
  let ask = $state<{ paths: string[]; dir: string; trust: boolean } | null>(null)
  const folderName = (d: string) => d.split(/[\\/]/).filter(Boolean).pop() ?? d
  const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p
  async function answer(yes: boolean) {
    const a = ask
    ask = null
    if (!a || !yes) return
    if (a.trust) app.update((c) => (c.trusted_dirs = [...(c.trusted_dirs ?? []), a.dir]))
    await importAll(a.paths)
  }
  async function importAll(midi: string[]) {
    {
      let last: string | null = null
      for (const p of midi) {
        try {
          last = await api.importMidi(p)
        } catch (e) {
          app.notify(t('app.add_failed', { err: String(e) }), 'error')
        }
      }
      await libRef?.rescan()
      if (last) {
        app.notify(midi.length > 1 ? t('app.added_many', { n: midi.length }) : t('app.added_one'), 'good')
        app.pendingSong = last
      }
    }
  }
  onMount(() => {
    if (!inTauri) return
    let off: (() => void) | undefined
    let gone = false
    import('@tauri-apps/api/webview').then(({ getCurrentWebview }) =>
      getCurrentWebview()
        .onDragDropEvent((ev) => {
          const d = ev.payload
          const k = window.devicePixelRatio || 1
          if (d.type === 'enter') drop = { lib: overLibrary(d.position.x / k, d.position.y / k), ok: d.paths.some(isMidi) }
          else if (d.type === 'over') drop = { lib: overLibrary(d.position.x / k, d.position.y / k), ok: drop?.ok ?? true }
          else if (d.type === 'leave') drop = null
          else if (d.type === 'drop') {
            drop = null
            dropped(d.paths, d.position.x / k, d.position.y / k)
          }
        })
        .then((f) => (gone ? f() : (off = f))),
    )
    return () => {
      gone = true
      off?.()
    }
  })

  onMount(() => {
    app.init()
    // Play from the computer keyboard (Virtual Piano layout) using physical key codes
    // so Russian layout / CapsLock never break notes, Shift plays black keys, and Ctrl
    // plays the extra 88-key range when Roblox 88-key layout is active.
    const SHIFT_DIGIT: Record<string, string> = { '1': '!', '2': '@', '3': '#', '4': '$', '5': '%', '6': '^', '7': '&', '8': '*', '9': '(', '0': ')' }
    const baseKeyFromCode = (code: string): string | null => {
      if (code.length === 6 && code.startsWith('Digit')) return code[5]
      if (code.length === 4 && code.startsWith('Key')) return code[3].toLowerCase()
      return null
    }
    const isTextInput = (target: EventTarget | null): boolean => {
      if (!(target instanceof HTMLElement)) return false
      if (target.closest('textarea,select,[contenteditable]')) return true
      const inp = target.closest('input') as HTMLInputElement | null
      if (!inp) return false
      return !['range', 'checkbox', 'radio', 'button', 'submit', 'reset'].includes(inp.type)
    }
    const down = new Map<string, number>()
    const kd = (e: KeyboardEvent) => {
      // keep WebView browser shortcuts (Find on F3, Reload on F5, Caret browsing on F7)
      // from firing inside the app window
      if (inTauri && (e.code === 'F3' || e.code === 'F5' || e.code === 'F7') && !e.altKey && !e.metaKey) {
        e.preventDefault()
      }
      if (!app.ready) return
      // In-app hotkey handler (WebView2 on Windows can bypass our own WH_KEYBOARD_LL hook
      // when Micro-Piano itself has keyboard focus; Rust deduplicates if both fire).
      if (!app.hotkeysSuspended) {
        const hk = matchHotkeyEvent(e, app.config)
        if (hk) {
          // Don't hijack typing shortcuts like Ctrl+A/C/V inside text fields
          const inText = isTextInput(e.target)
          const isFKey = /^F\d{1,2}$/.test(e.code)
          if (!inText || isFKey) {
            e.preventDefault()
            e.stopPropagation()
            if (!e.repeat) api.triggerHotkey(hk)
            return
          }
        }
      }
      if (e.repeat || e.altKey || e.metaKey) return
      if (isTextInput(e.target) || app.settingsOpen) return
      if (down.has(e.code)) return
      const base = baseKeyFromCode(e.code)
      if (!base) return
      let n = -1
      if (e.ctrlKey) {
        if (!e.shiftKey && app.config.tab === 'learn' && app.config.learn.input === 'keyboard' && app.config.qwerty.layout === 'roblox88') {
          n = app.labels88.indexOf('Ctrl+' + base)
          if (n >= 0) e.preventDefault()
        }
      } else if (e.shiftKey) {
        const ch = base >= '0' && base <= '9' ? SHIFT_DIGIT[base] : base.toUpperCase()
        n = app.labels61.indexOf(ch)
      } else {
        n = app.labels61.indexOf(base)
      }
      if (n < 0) return
      down.set(e.code, n)
      api.uiNote(true, n, 96)
    }
    const ku = (e: KeyboardEvent) => {
      const n = down.get(e.code)
      if (n === undefined) return
      down.delete(e.code)
      api.uiNote(false, n, 0)
    }
    const blur = () => {
      for (const n of down.values()) api.uiNote(false, n, 0)
      down.clear()
    }
    window.addEventListener('keydown', kd, true)
    window.addEventListener('keyup', ku)
    window.addEventListener('blur', blur)
    // no browser context menu inside the app window
    const cm = (e: MouseEvent) => inTauri && e.preventDefault()
    window.addEventListener('contextmenu', cm)
    return () => {
      window.removeEventListener('keydown', kd, true)
      window.removeEventListener('keyup', ku)
      window.removeEventListener('blur', blur)
      window.removeEventListener('contextmenu', cm)
    }
  })

  $effect(() => {
    if (!app.ready) return
    // the light theme is parked until it gets its own note effects
    document.documentElement.dataset.theme = app.config.theme === 'light' ? 'night' : app.config.theme
    document.documentElement.dataset.accent = app.config.accent
    document.documentElement.lang = currentLang()
  })
</script>

{#if app.error}
  <div class="fatal">
    <h1>{t('app.fatal')}</h1>
    <p class="mono">{app.error}</p>
  </div>
{:else if !app.ready}
  <div class="boot"><span class="pulse"></span></div>
{:else}
  <div class="shell">
    <TitleBar />
    <main>
      {#if app.config.tab === 'learn'}
        <LearnView bind:libRef />
      {:else if app.config.tab === 'midi'}
        <MidiView />
      {:else}
        <QwertyView />
      {/if}
      <QuickVolume />
      <SettingsDrawer onLibraryChanged={() => libRef?.rescan()} />
    </main>
  </div>
  {#if drop}
    <div class="dropzone" class:bad={!drop.ok} class:lib={drop.lib}>
      <div class="dz">
        {#if !drop.ok}{t('app.drop_bad')}{:else if drop.lib}{t('app.drop_lib')}{:else}{t('app.drop_open')}{/if}
      </div>
      {#if drop.ok && app.config.tab === 'learn' && !drop.lib}<div class="dzhint">{t('app.drop_hint')}</div>{/if}
    </div>
  {/if}
  {#if ask}
    <div class="askwrap" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && answer(false)}>
      <div class="ask" role="dialog" aria-modal="true" aria-labelledby="ask-t" tabindex="-1" onkeydown={(e) => e.key === 'Escape' && answer(false)}>
        <h3 id="ask-t">{t('app.ask_title', { dir: folderName(ask.dir) })}</h3>
        <p>
          {#if ask.paths.length === 1}{t('app.ask_one', { file: fileName(ask.paths[0]) })}
          {:else}{t('app.ask_many', { n: ask.paths.length })}{/if}
        </p>
        <p class="path mono" title={ask.dir}>{ask.dir}</p>
        <label class="trust">
          <input type="checkbox" bind:checked={ask.trust} />
          <span>{t('app.ask_trust')}</span>
        </label>
        <div class="btns">
          <button type="button" class="no" onclick={() => answer(false)}>{t('common.no')}</button>
          <!-- svelte-ignore a11y_autofocus -->
          <button type="button" class="yes" autofocus onclick={() => answer(true)}>{t('app.ask_yes')}</button>
        </div>
      </div>
    </div>
  {/if}
  {#if app.toast}
    <div class="toast {app.toast.kind}" transition:fly={{ y: 12, duration: 180 }} role="status">{app.toast.text}</div>
  {/if}
{/if}

<style>
  .shell {
    display: grid;
    grid-template-rows: var(--titlebar-h) 1fr;
    height: 100%;
  }
  main {
    min-height: 0;
    position: relative;
  }
  .boot {
    height: 100%;
    display: grid;
    place-items: center;
  }
  .pulse {
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--accent);
    animation: p 1s ease-in-out infinite alternate;
  }
  @keyframes p {
    to {
      transform: scale(1.8);
      opacity: 0.3;
    }
  }
  .fatal {
    padding: 40px;
  }
  .askwrap {
    position: fixed;
    inset: 0;
    z-index: 80;
    display: grid;
    place-items: center;
    background: rgba(0, 0, 0, 0.45);
  }
  .ask {
    width: min(440px, calc(100vw - 32px));
    padding: 20px 22px 18px;
    border-radius: 16px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow);
  }
  .ask h3 {
    margin: 0 0 8px;
    font-family: var(--font-display);
    font-size: 18px;
  }
  .ask p {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.45;
    overflow-wrap: anywhere;
  }
  .ask .path {
    font-size: var(--fs-xs);
    color: var(--faint);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .trust {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 12px 0 16px;
    font-size: var(--fs-sm);
    cursor: pointer;
  }
  .trust input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
  }
  .btns {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  .btns button {
    padding: 8px 16px;
    border-radius: 9px;
    font-size: var(--fs-sm);
    font-weight: 600;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--text);
  }
  .btns .yes {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--accent-ink);
  }
  .dropzone {
    position: fixed;
    inset: var(--titlebar-h) 0 0 0;
    z-index: 70;
    pointer-events: none;
    display: grid;
    place-content: center;
    gap: 8px;
    text-align: center;
    background: color-mix(in srgb, var(--bg, #05070d) 55%, transparent);
    border: 2px dashed var(--accent);
    border-radius: 14px;
    margin: 8px;
  }
  .dropzone.lib {
    border-color: var(--good);
  }
  .dropzone.bad {
    border-color: var(--wrong);
  }
  .dz {
    font-family: var(--font-display);
    font-size: 20px;
    font-weight: 700;
    padding: 14px 22px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
  }
  .dzhint {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .toast {
    position: fixed;
    left: 50%;
    bottom: 84px;
    translate: -50% 0;
    z-index: 60;
    padding: 10px 16px;
    border-radius: 12px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    box-shadow: var(--shadow);
    font-size: var(--fs-sm);
    font-weight: 560;
    max-width: 560px;
  }
  .toast.error {
    border-color: var(--wrong);
  }
  .toast.good {
    border-color: var(--good);
  }
</style>
