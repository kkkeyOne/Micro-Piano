<script lang="ts">
  import { app } from './state.svelte'
  import { api, windowAction } from './api'
  import { currentLang, t } from './i18n.svelte'
  import { noteName } from './render/keyboard'
  import type { Tab } from './types'
  import Icon from './ui/Icon.svelte'
  import Popover from './ui/Popover.svelte'
  import LearnSettings from './panels/LearnSettings.svelte'
  import QwertySettings from './panels/QwertySettings.svelte'
  import MidiSettings from './panels/MidiSettings.svelte'
  import MicSettings from './panels/MicSettings.svelte'

  type Menu = Tab | 'mic' | null
  let open = $state<Menu>(null)
  const anchors: Record<string, HTMLElement | null> = $state({})

  const tabs = $derived<{ id: Tab; label: string; short?: string; menu: boolean }[]>([
    { id: 'learn', label: t('tab.learn'), menu: true },
    { id: 'qwerty', label: t('tab.qwerty'), menu: true },
    { id: 'midi', label: t('tab.midi'), menu: true },
  ])
  const modeLabel = $derived.by(() => {
    const c = app.config
    return {
      learn:
        { wait: t('mode.wait'), free: t('mode.free'), listen: t('mode.listen') }[c.learn.mode] +
        (c.learn.send_keys ? ' · ' + (c.learn.input === 'keyboard' ? t('mode.in_game') : t('mode.to_game')) : ''),
      qwerty: c.qwerty.source === 'mic' ? t('mode.mic') : t('mode.midi_in'),
      midi: c.midi.source === 'mic' ? t('mode.mic') : t('mode.passthrough'),
    } as Record<Tab, string>
  })
  const profileLabel = $derived(app.config.active_profile === 'default' ? t('profile.default') : (app.status?.profile_name ?? '…'))

  // the settings drawer replaces any open dropdown
  $effect(() => {
    if (app.settingsOpen) open = null
  })

  function setTab(t: Tab) {
    if (app.config.tab !== t) app.update((c) => (c.tab = t))
  }
  function toggleMenu(m: Menu, tab?: Tab) {
    if (tab) setTab(tab)
    open = open === m ? null : m
    if (open === 'midi' || open === 'mic') app.refreshDevices()
  }

  function toggleLang() {
    const next = currentLang() === 'ru' ? 'en' : 'ru'
    app.update((c) => (c.language = next))
  }

  function clickBrand() {
    open = null
    if (app.settingsOpen) {
      app.settingsOpen = false
      app.hotkeysSuspended = false
      api.hotkeysSuspend(false)
    }
    if (app.config.tab !== 'learn') {
      setTab('learn')
      app.setLibOpen(true)
    } else {
      app.setLibOpen(!app.libOpen)
    }
  }

  // mic level → 0..1
  const lvl = $derived(Math.max(0, Math.min(1, (app.level + 85) / 70)))
  const gameLinkOn = $derived(app.config.tab === 'learn' ? app.config.learn.send_keys : app.config.qwerty.enabled)
  const qState = $derived(!app.status ? 'off' : !gameLinkOn ? 'paused' : app.status.target_ok ? 'live' : 'armed')
</script>

<header class="bar" data-tauri-drag-region>
  <button
    type="button"
    class="brand"
    title={app.config.tab === 'learn' ? (app.libOpen ? t('lib.hide_panel') : t('lib.show_panel')) : t('tab.learn')}
    aria-label={app.config.tab === 'learn' ? (app.libOpen ? t('lib.hide_panel') : t('lib.show_panel')) : t('tab.learn')}
    aria-expanded={app.config.tab === 'learn' ? app.libOpen : undefined}
    onclick={clickBrand}
  >
    <svg class="mark" viewBox="0 0 512 512" aria-hidden="true">
      <rect x="8" y="8" width="496" height="496" rx="116" class="m-bg" />
      <g transform="translate(76.8 33.84) scale(0.8678)" class="m-ink">
        <path d="M23 349V163L98 274.6L173 163V349" class="m-line" stroke-width="46" />
        <rect x="228" y="140" width="74" height="174" rx="37" />
        <rect x="250" y="310" width="30" height="47" />
        <rect x="219" y="342" width="92" height="30" rx="15" />
        <path d="M316 163H326A64 64 0 0 1 326 291H316" class="m-line bowl" stroke-width="44" />
      </g>
    </svg>
    <span class="word">Micro<span class="dash">-</span>Piano</span>
  </button>

  <nav class="tabs" aria-label={t('tab.modes_aria')}>
    {#each tabs as tb (tb.id)}
      <div class="tab" class:active={app.config.tab === tb.id} bind:this={anchors[tb.id]}>
        <button type="button" class="tl" onclick={() => setTab(tb.id)} aria-current={app.config.tab === tb.id ? 'page' : undefined}>
          {#if tb.id === 'qwerty'}<span class="qdot {qState}" title={qState === 'live' ? t('qdot.live') : qState === 'armed' ? t('qdot.armed') : t('qdot.paused')}></span>{/if}
          {#if tb.short}<span class="full">{tb.label}</span><span class="short">{tb.short}</span>{:else}<span>{tb.label}</span>{/if}
          {#if modeLabel[tb.id] && app.config.tab === tb.id}<span class="mode">{modeLabel[tb.id]}</span>{/if}
        </button>
        {#if tb.menu}
          <button type="button" class="chev" class:open={open === tb.id} aria-label={t('tab.menu_aria', { label: tb.label })} aria-expanded={open === tb.id} onclick={() => toggleMenu(tb.id, tb.id)}>
            <Icon name="chevron" size={15} stroke={2.2} />
          </button>
        {/if}
      </div>
    {/each}
  </nav>

  <div class="grow" data-tauri-drag-region></div>

  <div class="mic" bind:this={anchors.mic}>
    <button type="button" class="mic-main" onclick={() => toggleMenu('mic')} title={app.clip ? t('mic.clip_title') : (app.status?.mic ?? t('mic.not_found'))}>
      <span class="bars" class:dead={!app.status?.mic || app.config.mic_muted} class:clip={app.clip}>
        {#each [0.12, 0.3, 0.5, 0.7, 0.88] as th, i (i)}
          <i class:lit={lvl > th} style="height:{6 + i * 2.5}px"></i>
        {/each}
      </span>
      <span class="mic-name">{profileLabel}</span>
      <span class="last mono">{app.lastNote !== null ? noteName(app.lastNote) : '—'}</span>
      <span class="chev small" class:open={open === 'mic'}><Icon name="chevron" size={14} stroke={2.2} /></span>
    </button>
  </div>

  <button
    type="button"
    class="lang mono"
    aria-label={t('lang.switch_title')}
    title={t('lang.switch_title')}
    onclick={toggleLang}>{currentLang().toUpperCase()}</button
  >

  <button
    type="button"
    class="tool"
    class:on={app.settingsOpen}
    aria-label={t('set.title')}
    aria-expanded={app.settingsOpen}
    title={t('set.title')}
    onclick={() => {
      open = null
      app.openSettings()
    }}><Icon name="gear" size={17} /></button
  >

  <div class="win">
    <button
      type="button"
      class="pin"
      class:pinned={app.config.always_on_top}
      aria-pressed={app.config.always_on_top}
      aria-label={t('pin.aria')}
      title={app.config.always_on_top ? t('pin.on') : t('pin.off')}
      onclick={() => app.update((c) => (c.always_on_top = !c.always_on_top))}><Icon name="pin" size={15} /></button
    >
    <button type="button" aria-label={t('common.minimize')} onclick={() => windowAction('min')}><Icon name="min" size={15} /></button>
    <button type="button" aria-label={t('common.maximize')} onclick={() => windowAction('max')}><Icon name="max" size={13} /></button>
    <button type="button" class="close" aria-label={t('common.close')} onclick={() => windowAction('close')}><Icon name="close" size={15} /></button>
  </div>
</header>

{#if open === 'learn'}
  <Popover anchor={anchors.learn} onclose={() => (open = null)} title={t('pop.learn')}>
    <LearnSettings />
  </Popover>
{:else if open === 'qwerty'}
  <Popover anchor={anchors.qwerty} onclose={() => (open = null)} title={t('pop.qwerty')} width={400}>
    <QwertySettings />
  </Popover>
{:else if open === 'midi'}
  <Popover anchor={anchors.midi} onclose={() => (open = null)} title={t('pop.midi')} width={400}>
    <MidiSettings />
  </Popover>
{:else if open === 'mic'}
  <Popover anchor={anchors.mic} onclose={() => (open = null)} title={t('pop.mic')} width={420} align="right">
    <MicSettings
      onCalibrate={() => {
        open = null
        app.openSettings('instruments')
      }}
    />
  </Popover>
{/if}

<style>
  .bar {
    height: var(--titlebar-h);
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 0 0 14px;
    background: var(--bg);
    border-bottom: 1px solid var(--line);
    position: relative;
    z-index: 20;
  }
  .brand {
    flex: none;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 4px 10px 4px 4px;
    margin-left: -4px;
    border: 0;
    border-radius: 9px;
    background: none;
    color: inherit;
    transition:
      background 0.15s var(--ease),
      transform 0.12s var(--ease);
  }
  .brand:hover {
    background: var(--surface-2);
  }
  .brand:active {
    transform: scale(0.98);
  }
  .mark {
    width: 26px;
    height: 26px;
    flex: none;
  }
  /* the logo stays black on white in every theme */
  .m-bg {
    fill: #fff;
    stroke: var(--line-strong);
    stroke-width: 10;
  }
  .m-ink {
    fill: #0b0c10;
  }
  .m-line {
    fill: none;
    stroke: #0b0c10;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  /* the bowl of the P is cut flat where it faces the microphone */
  .m-line.bowl {
    stroke-linecap: butt;
  }
  .word {
    white-space: nowrap;
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 14px;
    letter-spacing: -0.01em;
  }
  .dash {
    color: var(--accent);
    padding: 0 1px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    height: 100%;
    align-items: center;
    /* in an extreme squeeze the tabs get clipped, never the window buttons */
    min-width: 0;
    overflow: hidden;
    flex: 0 1 auto;
  }
  .tab {
    display: flex;
    align-items: center;
    height: 36px;
    border-radius: 10px;
    border: 1px solid transparent;
    transition:
      background 0.15s var(--ease),
      border-color 0.15s var(--ease);
  }
  .tab:hover {
    background: var(--surface-2);
  }
  .tab.active {
    background: var(--surface-2);
    border-color: var(--line-strong);
  }
  .tl {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 100%;
    border: 0;
    background: none;
    padding: 0 6px 0 12px;
    font-weight: 600;
    font-size: var(--fs-md);
    color: var(--muted);
    white-space: nowrap;
  }
  .tab:not(:has(.chev)) .tl {
    padding-right: 12px;
  }
  .tab.active .tl {
    color: var(--text);
  }
  .mode {
    font-size: var(--fs-xs);
    font-weight: 500;
    color: var(--faint);
    padding: 1px 7px;
    border-radius: 6px;
    background: var(--surface-3);
  }
  .tab.active .mode {
    color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .chev {
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    margin-right: 4px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--faint);
    transition:
      transform 0.18s var(--ease),
      color 0.15s,
      background 0.15s;
  }
  .chev:hover {
    color: var(--text);
    background: var(--surface-3);
  }
  .chev.open {
    transform: rotate(90deg);
    color: var(--accent);
  }
  .chev.small {
    width: 18px;
    height: 18px;
    margin: 0;
  }
  .qdot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--faint);
  }
  .qdot.live {
    background: var(--good);
    box-shadow: 0 0 8px var(--good);
  }
  .qdot.armed {
    background: var(--accent);
  }
  .qdot.paused {
    background: var(--warn);
  }
  .grow {
    flex: 1;
    height: 100%;
  }
  .mic-main {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 8px 0 12px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--surface);
    max-width: 250px;
    min-width: 0;
  }
  .mic-main:hover {
    border-color: var(--line-strong);
  }
  .bars {
    display: flex;
    align-items: flex-end;
    gap: 2px;
    height: 16px;
  }
  .bars i {
    width: 3px;
    border-radius: 2px;
    background: var(--line-strong);
    transition: background 0.08s;
  }
  .bars i.lit {
    background: var(--accent);
  }
  .bars.clip i.lit {
    background: var(--wrong);
  }
  .bars.dead i {
    background: var(--wrong);
    opacity: 0.5;
  }
  .mic-name {
    font-size: var(--fs-sm);
    font-weight: 560;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .last {
    font-size: var(--fs-sm);
    font-weight: 700;
    color: var(--accent);
    min-width: 34px;
    text-align: center;
  }
  .lang {
    flex: none;
    display: grid;
    place-items: center;
    height: 30px;
    min-width: 36px;
    padding: 0 7px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--muted);
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.05em;
    transition:
      color 0.15s,
      background 0.15s,
      border-color 0.15s;
  }
  .lang:hover {
    color: var(--text);
    background: var(--surface-2);
    border-color: var(--line-strong);
  }
  .tool {
    display: grid;
    place-items: center;
    width: 28px;
    height: 26px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--faint);
  }
  .tool {
    width: 34px;
    height: 34px;
    border-radius: 9px;
    color: var(--muted);
  }
  .tool:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .tool.on {
    background: var(--surface-2);
    color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--line-strong);
  }
  .tool.on :global(svg) {
    transform: rotate(45deg);
    transition: transform 0.3s var(--ease);
  }
  .win {
    flex: none;
    display: flex;
    height: 100%;
    margin-left: 4px;
  }
  .win button {
    width: 46px;
    height: 100%;
    border: 0;
    background: none;
    color: var(--muted);
    display: grid;
    place-items: center;
  }
  .win button:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .win .close:hover {
    background: #e5334f;
    color: #fff;
  }
  .mic {
    min-width: 0;
    flex: 0 1 auto;
  }
  @media (max-width: 1440px) {
    .mode {
      display: none;
    }
  }

  .short {
    display: none;
  }
  @media (max-width: 1120px) {
    .mic-name {
      display: none;
    }
    .full {
      display: none;
    }
    .short {
      display: inline;
    }
    .win button {
      width: 40px;
    }
  }
  .win .pin.pinned {
    color: var(--accent);
  }
  .win .pin.pinned :global(svg) {
    transform: rotate(-30deg);
  }
</style>
