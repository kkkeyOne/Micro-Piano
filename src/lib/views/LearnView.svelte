<script lang="ts">
  import { onMount } from 'svelte'
  import { app, live, onNote } from '../state.svelte'
  import { api, on } from '../api'
  import { t } from '../i18n.svelte'
  import { Lesson } from '../lesson.svelte'
  import { countWhites, expandRange, fitRange, noteName } from '../render/keyboard'
  import { NoteState, type Frame, type KeyLight, type Stage, type StageNote } from '../render/stage'
  import type { LearnConfig, LibEntry, NoteEvent } from '../types'
  import StageCanvas from '../StageCanvas.svelte'
  import Library from './Library.svelte'
  import Icon from '../ui/Icon.svelte'
  import Segmented from '../ui/Segmented.svelte'

  let { libRef = $bindable() }: { libRef?: { rescan: () => Promise<void> } } = $props()

  const lesson = new Lesson()
  let stage: Stage | null = null
  let entries = $state<LibEntry[]>([])
  let range = $state<[number, number]>([36, 96])
  let loadingSong = $state(false)
  let lib: Library | undefined = $state()

  // ---- collapsible / draggable MIDI library sidebar
  let learnEl: HTMLDivElement | undefined = $state()
  let stageBoxEl: HTMLDivElement | undefined = $state()
  let learnW = $state(0)
  let stageW = $state(0)
  let libOpen = $state(readLibOpen())
  let libCustomW = $state<number | null>(null)
  let dragW = $state<number | null>(null)
  let draggingLib = $state(false)

  function readLibOpen(): boolean {
    try {
      return localStorage.getItem('mp.libOpen') !== '0'
    } catch {
      return true
    }
  }
  function setLibOpen(v: boolean) {
    libOpen = v
    try {
      localStorage.setItem('mp.libOpen', v ? '1' : '0')
    } catch {
      /* ignore */
    }
  }

  const defaultLibW = $derived(learnW > 0 && learnW <= 1240 ? 230 : 272)
  const openLibW = $derived(libCustomW ?? defaultLibW)
  const activeLibW = $derived(dragW !== null ? dragW : libOpen ? openLibW : 0)

  // Keep white-key width steady when the sidebar narrows/collapses: reveal additional keys instead of stretching.
  const displayRange = $derived.by<[number, number]>(() => {
    const [baseLo, baseHi] = range
    if (!learnW || !stageW) return range
    const refStageW = Math.max(320, learnW - defaultLibW)
    if (stageW <= refStageW + 4) return range
    const baseWhites = countWhites(baseLo, baseHi)
    const wantWhites = Math.round(baseWhites * (stageW / refStageW))
    return expandRange(baseLo, baseHi, wantWhites)
  })

  type LibDrag = { id: number; startX: number; startW: number; curW: number; lastX: number; lastT: number; v: number }
  let libDrag: LibDrag | null = null

  function onDividerDown(e: PointerEvent) {
    if (e.button !== 0 || !libOpen) return
    e.preventDefault()
    e.stopPropagation()
    const startW = openLibW
    libDrag = { id: e.pointerId, startX: e.clientX, startW, curW: startW, lastX: e.clientX, lastT: performance.now(), v: 0 }
    ;(e.currentTarget as HTMLElement).setPointerCapture(e.pointerId)
    draggingLib = true
    dragW = startW
  }
  function onDividerMove(e: PointerEvent) {
    if (!libDrag || e.pointerId !== libDrag.id) return
    if (!(e.buttons & 1)) {
      finishLibDrag(false)
      return
    }
    const now = performance.now()
    const dt = now - libDrag.lastT
    if (dt > 0) {
      libDrag.v = 0.6 * libDrag.v + 0.4 * ((e.clientX - libDrag.lastX) / dt)
      libDrag.lastX = e.clientX
      libDrag.lastT = now
    }
    const maxW = Math.min(380, Math.max(280, Math.round(learnW * 0.34) || 340))
    const nextW = Math.max(0, Math.min(maxW, libDrag.startW + (e.clientX - libDrag.startX)))
    libDrag.curW = nextW
    dragW = nextW
  }
  function onDividerUp(e: PointerEvent) {
    if (!libDrag || e.pointerId !== libDrag.id) return
    finishLibDrag(true)
  }
  function onDividerCancel() {
    finishLibDrag(false)
  }
  function finishLibDrag(commit: boolean) {
    const d = libDrag
    if (!d) return
    libDrag = null
    draggingLib = false
    dragW = null
    if (!commit) return
    const dx = d.curW - d.startW
    const shouldCollapse = d.curW < 145 || (d.v < -0.55 && dx < -30)
    if (shouldCollapse) {
      setLibOpen(false)
    } else if (d.curW >= 190) {
      libCustomW = Math.round(d.curW)
    }
  }
  function onDividerKey(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft' || e.key === 'Enter' || e.key === ' ') {
      e.preventDefault()
      setLibOpen(false)
    }
  }

  $effect(() => {
    if (!learnEl || !stageBoxEl) return
    const sync = () => {
      if (learnEl) learnW = learnEl.clientWidth
      if (stageBoxEl) stageW = stageBoxEl.clientWidth
    }
    sync()
    const ro = new ResizeObserver(sync)
    ro.observe(learnEl)
    ro.observe(stageBoxEl)
    return () => ro.disconnect()
  })

  $effect(() => {
    libRef = lib
  })

  $effect(() => {
    lesson.setConfig($state.snapshot(app.config.learn))
  })

  // a MIDI file dropped onto the window
  $effect(() => {
    const p = app.pendingSong
    if (!p) return
    app.pendingSong = null
    pick(p)
  })

  const srcFor = { mic: 'mic', midi: 'midi', keyboard: 'key' } as const

  function isTextInput(target: EventTarget | null): boolean {
    if (!(target instanceof HTMLElement)) return false
    if (target.closest('textarea,select,[contenteditable]')) return true
    const inp = target.closest('input') as HTMLInputElement | null
    if (!inp) return false
    return !['range', 'checkbox', 'radio', 'button', 'submit', 'reset'].includes(inp.type)
  }

  function effectiveLabels(cfg: LearnConfig): 'none' | 'notes' | 'qwerty' {
    if (cfg.labels === 'auto') return cfg.input === 'keyboard' ? 'qwerty' : 'notes'
    return cfg.labels
  }

  function waitLabel(n: number): string {
    if (effectiveLabels(app.config.learn) === 'qwerty') {
      const lab = app.labels()[n]
      if (lab) return lab
    }
    return noteName(n)
  }

  onMount(() => {
    lib?.rescan()
    const last = app.config.last_song
    if (last) pick(last, true)
    const off = onNote((e: NoteEvent) => {
      if (e.src === srcFor[app.config.learn.input] || e.src === 'ui') lesson.input(e)
    })
    const key = (e: KeyboardEvent) => {
      if (isTextInput(e.target) || app.settingsOpen) return
      if (e.code === 'Space') {
        e.preventDefault()
        lesson.toggle()
      } else if (e.code === 'Home') lesson.restart()
    }
    window.addEventListener('keydown', key)
    // global hotkeys (Settings → Binds), also while the game is in front
    let offHotkey: (() => void) | undefined
    let gone = false
    on<string>('hotkey', (id) => {
      if (id === 'learn_pause') {
        if (lesson.song) lesson.toggle()
      } else if (id === 'learn_slower' || id === 'learn_faster') {
        const d = id === 'learn_faster' ? 0.05 : -0.05
        app.update((c) => (c.learn.speed = Math.max(0.25, Math.min(1.5, Math.round((c.learn.speed + d) * 100) / 100))))
        app.notify(t('learn.tempo_toast', { pct: Math.round(app.config.learn.speed * 100) }))
      }
    }).then((f) => (gone ? f() : (offHotkey = f)))
    return () => {
      gone = true
      offHotkey?.()
      off()
      window.removeEventListener('keydown', key)
      lesson.pause()
    }
  })

  async function pick(path: string, quiet = false) {
    loadingSong = true
    try {
      const song = await api.loadSong(path)
      lesson.load(song, $state.snapshot(app.config.learn))
      range = fitRange(song.notes.map((n) => n.n))
      // «Авто» layout: the song decides between 61 and 88 keys
      if (app.config.qwerty.layout_auto) {
        const wide = song.notes.some((n) => n.n < 36 || n.n > 96)
        const want = wide ? 'roblox88' : 'roblox61'
        if (app.config.qwerty.layout !== want) {
          app.update((c) => (c.qwerty.layout = want))
          if (!quiet) app.notify(wide ? t('learn.layout88_toast') : t('learn.layout61_toast'))
        }
      }
      if (app.config.last_song !== path) app.update((c) => (c.last_song = path))
    } catch (e) {
      if (!quiet) app.notify(t('learn.open_err', { err: String(e) }), 'error')
    } finally {
      loadingSong = false
    }
  }

  // ---------------------------------------------------------------- frame
  const notesBuf: StageNote[] = []
  const keys = new Map<number, KeyLight>()
  let pulse = 0

  function frame(dt: number): Frame {
    lesson.tick(dt)
    pulse += dt
    const song = lesson.song
    const cfg = app.config.learn
    if (stage) {
      for (const s of lesson.sparks) stage.burst(s.n, s.hand, 1)
    }
    lesson.sparks.length = 0
    notesBuf.length = 0
    keys.clear()
    const t = lesson.t
    if (song) {
      const from = t - 10
      const to = t + cfg.lookahead + 0.5
      const ns = song.notes
      // binary search first note with s >= from
      let lo = 0,
        hi = ns.length
      while (lo < hi) {
        const m = (lo + hi) >> 1
        if (ns[m].s < from) lo = m + 1
        else hi = m
      }
      for (let i = lo; i < ns.length && ns[i].s <= to; i++) {
        const n = ns[i]
        if (n.s + n.d < t - 0.5) continue
        let st = lesson.states[i] as NoteState
        if (!lesson.practiced(n) && cfg.mode !== 'listen' && st === NoteState.Upcoming) st = NoteState.Ghost
        notesBuf.push({ n: n.n, s: n.s, d: n.d, hand: n.hand, state: st })
        // accompaniment / listen notes light their keys while sounding
        if (st === NoteState.Active && n.s <= t && t <= n.s + n.d && !lesson.practiced(n)) keys.set(n.n, { tint: n.hand === 1 ? 'lh' : 'rh', amount: 0.55 })
      }
      // hints for what to play now
      if (lesson.waiting) {
        const a = 0.35 + 0.25 * Math.sin(pulse * 7)
        for (const n of lesson.waitingFor) keys.set(n, { tint: 'hint', amount: a })
      }
    }
    // what the player is holding
    const want = srcFor[cfg.input]
    for (const [n, e] of live.held) {
      if (e.src !== want && e.src !== 'ui') continue
      const step = lesson.steps[lesson.stepIdx]
      let tint: KeyLight['tint'] = 'accent'
      if (song && step) {
        const idx = step.notes.find((i) => song.notes[i].n === n)
        if (idx !== undefined) tint = song.notes[idx].hand === 1 ? 'lh' : 'rh'
      }
      keys.set(n, { tint, amount: 1 })
    }
    const nowMs = performance.now()
    for (const [n, until] of lesson.wrongFlash) {
      if (nowMs > until) lesson.wrongFlash.delete(n)
      else keys.set(n, { tint: 'wrong', amount: Math.min(1, (until - nowMs) / 200) })
    }
    const labels = app.labels()
    const labMode = effectiveLabels(cfg)
    return {
      time: t,
      lookahead: cfg.lookahead,
      mode: 'fall',
      notes: notesBuf,
      keys,
      bars: song?.bars,
      labels: labMode === 'notes' ? noteName : labMode === 'qwerty' ? (n) => labels[n] : undefined,
      keyLabels: labMode === 'qwerty' ? (n) => labels[n] : undefined,
      pulse,
    }
  }

  function fmt(s: number) {
    const neg = s < 0
    s = Math.abs(s)
    return `${neg ? '-' : ''}${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, '0')}`
  }

  const handsInfo = $derived.by(() => {
    const s = lesson.song
    if (!s) return ''
    const r = s.notes.filter((n) => n.hand === 0).length
    return t('learn.hands_info', { total: s.notes.length, r, l: s.notes.length - r })
  })
  const scrubPct = $derived(lesson.song ? Math.max(0, (lesson.uiTime - lesson.startTime) / (lesson.duration - lesson.startTime)) * 100 : 0)
</script>

<div class="learn" class:dragging={draggingLib} bind:this={learnEl}>
  <div class="lib-wrap" class:closed={!libOpen && !draggingLib} class:dragging={draggingLib} style:width={`${activeLibW}px`} aria-hidden={!libOpen && !draggingLib}>
    <div class="lib-inner" style:width={`${Math.max(openLibW, activeLibW)}px`}>
      <Library bind:this={lib} bind:entries current={lesson.song?.path ?? null} onpick={(p) => pick(p)} />
    </div>
  </div>
  {#if libOpen || draggingLib}
    <div class="lib-divider-slot">
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <div
        class="lib-divider"
        class:active={draggingLib}
        role="separator"
        aria-orientation="vertical"
        aria-label={t('lib.drag_panel')}
        title={t('lib.drag_panel')}
        tabindex="0"
        onpointerdown={onDividerDown}
        onpointermove={onDividerMove}
        onpointerup={onDividerUp}
        onpointercancel={onDividerCancel}
        onlostpointercapture={onDividerCancel}
        ondblclick={() => setLibOpen(false)}
        onkeydown={onDividerKey}
      ></div>
    </div>
  {/if}

  <section class="main">
    <div class="stagebox" bind:this={stageBoxEl}>
      <StageCanvas {frame} lo={displayRange[0]} hi={displayRange[1]} onready={(s) => (stage = s)} onkey={(n, on) => api.uiNote(on, n, 96)} />

      {#if !libOpen && !draggingLib}
        <div class="lib-edge">
          <button type="button" class="lib-pull" title={t('lib.show_panel')} aria-label={t('lib.show_panel')} onclick={() => setLibOpen(true)}>
            <Icon name="chevron" size={16} stroke={2.2} />
          </button>
        </div>
      {/if}

      {#if lesson.song}
        {@const fav = app.isFavorite(lesson.song.path)}
        <div class="songinfo" class:playing={lesson.playing}>
          <div class="sname">{lesson.song.name}</div>
          <div class="smeta">
            <span class="mono">{Math.round(lesson.song.bpm)} BPM · {handsInfo}</span>
            <button
              type="button"
              class="sfav"
              class:on={fav}
              aria-pressed={fav}
              title={fav ? t('learn.fav_rm_title') : t('learn.fav_add_title')}
              onclick={() => lesson.song && app.toggleFavorite(lesson.song.path)}
              ><Icon name={fav ? 'starfill' : 'star'} size={13} /><span>{fav ? t('learn.fav_in') : t('learn.fav_add')}</span></button
            >
          </div>
        </div>
        {#if lesson.waiting && lesson.waitingFor.length}
          <div class="waitchip">
            <span class="wl">{t('learn.play_prompt')}</span>
            {#each lesson.waitingFor as n (n)}<span class="wn mono">{waitLabel(n)}</span>{/each}
          </div>
        {/if}
        {#if !lesson.playing && !lesson.finished && lesson.uiTime <= lesson.startTime + 0.01}
          <div class="hintcenter">
            <button type="button" class="bigplay" onclick={() => lesson.toggle()} aria-label={t('learn.start_aria')}><Icon name="play" size={30} /></button>
            <p>{t('learn.space_hint')}
              {#if app.config.learn.mode === 'wait'}
                {t('learn.wait_hint')}{/if}
            </p>
          </div>
        {/if}
      {:else if !loadingSong}
        <div class="emptystage">
          <h2>{t('learn.empty_title')}</h2>
          <p>{t('learn.empty_p1')} <b>{{ mic: t('learn.src_mic'), midi: t('learn.src_midi'), keyboard: t('learn.src_kb') }[app.config.learn.input]}</b> {t('learn.empty_p2')}</p>
        </div>
      {/if}

      {#if lesson.finished}
        <div class="results">
          <div class="rlab">{t('learn.result')}</div>
          <div class="acc num">{Math.round(lesson.accuracy * 100)}<span>%</span></div>
          <div class="rrow">
            <div><b class="num">{lesson.score.hit}</b><span>{t('learn.hits')}</span></div>
            <div><b class="num">{lesson.score.missed}</b><span>{t('learn.misses')}</span></div>
            <div><b class="num">{lesson.score.wrong}</b><span>{t('learn.wrongs')}</span></div>
            <div><b class="num">{lesson.score.best}</b><span>{t('learn.best')}</span></div>
          </div>
          <button type="button" class="again" onclick={() => lesson.restart()}><Icon name="restart" size={16} /> {t('learn.again')}</button>
        </div>
      {/if}
    </div>

    <footer class="transport">
      <button type="button" class="play" onclick={() => lesson.toggle()} disabled={!lesson.song} aria-label={lesson.playing ? t('learn.pause') : t('learn.play')}>
        <Icon name={lesson.playing ? 'pause' : 'play'} size={20} />
      </button>
      <button type="button" class="tb" onclick={() => lesson.restart()} disabled={!lesson.song} aria-label={t('learn.restart_aria')} title={t('learn.restart_title')}><Icon name="restart" size={17} /></button>
      <span class="time mono">{fmt(lesson.uiTime)} <span>/ {fmt(lesson.duration)}</span></span>
      <div class="scrub">
        <input
          id="learn-scrub"
          type="range"
          min={lesson.song ? lesson.startTime : 0}
          max={Math.max(1, lesson.duration)}
          step="0.01"
          value={lesson.uiTime}
          disabled={!lesson.song}
          style="--p:{scrubPct}%"
          oninput={(e) => lesson.seek(parseFloat((e.target as HTMLInputElement).value))}
          aria-label={t('learn.scrub_aria')}
        />
      </div>
      <Segmented
        size="sm"
        value={app.config.learn.mode}
        onchange={(v) => app.update((c) => (c.learn.mode = v))}
        options={[
          { value: 'wait', label: t('learn.wait') },
          { value: 'free', label: t('learn.free_short') },
          { value: 'listen', label: t('learn.listen') },
        ]}
      />
      <Segmented
        size="sm"
        value={app.config.learn.hands}
        onchange={(v) => app.update((c) => (c.learn.hands = v))}
        options={[
          { value: 'both', label: t('learn.hands_both') },
          { value: 'left', label: t('learn.hands_l'), hint: t('learn.hands_l_hint') },
          { value: 'right', label: t('learn.hands_r'), hint: t('learn.hands_r_hint') },
        ]}
      />
      <button
        type="button"
        class="speed mono"
        title={t('learn.speed_title')}
        onclick={() => app.update((c) => (c.learn.speed = c.learn.speed >= 1.5 ? 0.25 : Math.round((c.learn.speed + 0.25) * 100) / 100))}
        onwheel={(e) => {
          e.preventDefault()
          app.update((c) => (c.learn.speed = Math.max(0.25, Math.min(1.5, Math.round((c.learn.speed + (e.deltaY < 0 ? 0.05 : -0.05)) * 100) / 100))))
        }}><Icon name="speed" size={15} /> {Math.round(app.config.learn.speed * 100)}%</button
      >
      <div class="score">
        <span class="sc"><b class="num">{Math.round(lesson.accuracy * 100)}%</b><i>{t('learn.accuracy')}</i></span>
        <span class="sc"><b class="num">{lesson.score.streak}</b><i>{t('learn.streak')}</i></span>
      </div>
    </footer>
  </section>
</div>

<style>
  .learn {
    display: flex;
    height: 100%;
    min-height: 0;
  }
  .learn.dragging {
    user-select: none;
  }
  .lib-wrap {
    position: relative;
    flex: none;
    height: 100%;
    min-height: 0;
    overflow: hidden;
    transition: width 0.22s var(--ease);
  }
  .lib-wrap.dragging {
    transition: none;
  }
  .lib-wrap.closed {
    pointer-events: none;
  }
  .lib-inner {
    height: 100%;
    min-height: 0;
  }
  .lib-divider-slot {
    position: relative;
    width: 0;
    flex: none;
    z-index: 14;
  }
  .lib-divider {
    position: absolute;
    top: 0;
    bottom: 0;
    left: -5px;
    width: 10px;
    cursor: ew-resize;
    touch-action: none;
    outline: none;
  }
  .lib-divider::before {
    content: '';
    position: absolute;
    top: 18px;
    bottom: 18px;
    left: 4px;
    width: 2px;
    border-radius: 2px;
    background: var(--accent);
    opacity: 0;
    transition: opacity 0.15s var(--ease);
  }
  .lib-divider:hover::before,
  .lib-divider:focus-visible::before {
    opacity: 0.45;
  }
  .lib-divider.active::before {
    opacity: 0.85;
  }
  /* Left-edge hover zone to restore the collapsed song list: clears the song header above
     and stays above the interactive piano keyboard below. */
  .lib-edge {
    position: absolute;
    left: 0;
    top: 88px;
    bottom: 30%;
    width: 28px;
    z-index: 12;
  }
  .lib-pull {
    position: absolute;
    left: 0;
    top: 50%;
    display: grid;
    place-items: center;
    width: 26px;
    height: 54px;
    padding-right: 2px;
    border: 1px solid var(--line-strong);
    border-left: 0;
    border-radius: 0 12px 12px 0;
    background: color-mix(in srgb, var(--surface) 92%, transparent);
    color: var(--text);
    backdrop-filter: blur(10px);
    box-shadow: 4px 6px 20px rgb(0 0 0 / 0.45);
    opacity: 0;
    transform: translate(-100%, -50%);
    transition:
      transform 0.2s var(--ease),
      opacity 0.18s var(--ease),
      background 0.15s var(--ease),
      color 0.15s var(--ease);
  }
  .lib-edge:hover .lib-pull,
  .lib-pull:focus-visible {
    opacity: 1;
    transform: translate(0, -50%);
  }
  .lib-pull:hover {
    background: var(--surface-2);
    color: var(--accent);
  }
  .main {
    flex: 1;
    display: grid;
    grid-template-rows: 1fr auto;
    min-height: 0;
    min-width: 0;
  }
  .stagebox {
    position: relative;
    min-height: 0;
    overflow: hidden;
  }
  .songinfo {
    position: absolute;
    top: 10px;
    left: 10px;
    z-index: 10;
    max-width: min(56%, calc(100% - 210px));
    padding: 6px 12px 8px 10px;
    border-radius: 12px;
    border: 1px solid transparent;
    background: transparent;
    transform-origin: top left;
    transition:
      opacity 0.22s var(--ease),
      transform 0.22s var(--ease),
      background 0.2s var(--ease),
      border-color 0.2s var(--ease),
      box-shadow 0.22s var(--ease);
  }
  .songinfo.playing {
    opacity: 0.22;
    transform: translateY(-2px) scale(0.96);
  }
  .songinfo.playing:hover,
  .songinfo.playing:focus-within {
    opacity: 1;
    transform: translateY(2px) scale(1.02);
    background: color-mix(in srgb, var(--surface) 90%, transparent);
    border-color: var(--line-strong);
    backdrop-filter: blur(10px);
    box-shadow: 0 10px 28px rgb(0 0 0 / 0.48);
  }
  .smeta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  /* the star lives on the info line under the title, so long names can't push it away */
  .sfav {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 8px 2px 6px;
    border-radius: 7px;
    border: 1px solid transparent;
    background: none;
    color: var(--faint);
    font-size: var(--fs-xs);
    font-family: var(--font-body);
    opacity: 0;
    transition:
      opacity 0.15s var(--ease),
      color 0.15s,
      background 0.15s,
      border-color 0.15s;
  }
  .songinfo:hover .sfav,
  .sfav:focus-visible,
  .sfav.on {
    opacity: 1;
  }
  .sfav:hover {
    color: var(--warn);
    background: var(--surface-2);
    border-color: var(--line);
  }
  .sfav.on {
    color: var(--warn);
  }
  .sname {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-lg);
    letter-spacing: -0.01em;
    text-wrap: balance;
    text-shadow: 0 2px 12px var(--stage);
  }
  .smeta {
    font-size: var(--fs-xs);
    color: var(--muted);
    margin-top: 3px;
  }
  .waitchip {
    position: absolute;
    top: 16px;
    left: 50%;
    translate: -50% 0;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 8px 6px 12px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface) 88%, transparent);
    border: 1px solid var(--line-strong);
    backdrop-filter: blur(8px);
  }
  .wl {
    font-size: var(--fs-xs);
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.08em;
    margin-right: 2px;
  }
  .wn {
    font-weight: 700;
    font-size: var(--fs-sm);
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--surface-3);
    color: var(--text);
  }
  .hintcenter,
  .emptystage {
    position: absolute;
    left: 50%;
    top: 40%;
    translate: -50% -50%;
    text-align: center;
    max-width: 460px;
  }
  .hintcenter p,
  .emptystage p {
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.55;
  }
  .emptystage h2 {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-xl);
    margin: 0 0 8px;
  }
  .bigplay {
    width: 76px;
    height: 76px;
    border-radius: 50%;
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
    display: inline-grid;
    place-items: center;
    padding-left: 5px;
    box-shadow: 0 0 0 10px color-mix(in srgb, var(--accent) 14%, transparent), 0 0 60px color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .results {
    position: absolute;
    left: 50%;
    top: 42%;
    translate: -50% -50%;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-radius: 20px;
    padding: 24px 28px;
    text-align: center;
    box-shadow: var(--shadow);
    min-width: 380px;
  }
  .rlab {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .acc {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 64px;
    line-height: 1.1;
    background: linear-gradient(90deg, var(--rh), var(--lh));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  .acc span {
    font-size: 32px;
  }
  .rrow {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 10px;
    margin: 14px 0 18px;
  }
  .rrow div {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .rrow b {
    font-size: var(--fs-lg);
  }
  .rrow span {
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .again {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 10px;
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 650;
    padding: 9px 18px;
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 16px;
    border-top: 1px solid var(--line);
    background: var(--bg);
    min-width: 0;
  }
  .play {
    width: 40px;
    height: 40px;
    border-radius: 50%;
    border: 0;
    background: var(--text);
    color: var(--bg);
    display: grid;
    place-items: center;
    flex: none;
  }
  .play:disabled,
  .tb:disabled {
    opacity: 0.4;
  }
  .tb {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 8px;
    border: 0;
    background: none;
    color: var(--muted);
    flex: none;
  }
  .tb:hover {
    background: var(--surface-2);
    color: var(--text);
  }
  .time {
    font-size: var(--fs-sm);
    font-weight: 600;
    white-space: nowrap;
  }
  .time span {
    color: var(--faint);
    font-weight: 400;
  }
  .scrub {
    flex: 1;
    min-width: 80px;
  }
  .scrub input {
    width: 100%;
    appearance: none;
    height: 5px;
    border-radius: 5px;
    background: linear-gradient(90deg, var(--rh), var(--lh)) 0 0 / var(--p) 100% no-repeat, var(--surface-3);
  }
  .scrub input::-webkit-slider-thumb {
    appearance: none;
    width: 13px;
    height: 13px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 0 0 3px var(--bg);
  }
  .speed {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    border-radius: 8px;
    padding: 5px 9px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--text);
    flex: none;
  }
  .score {
    display: flex;
    gap: 14px;
    padding-left: 4px;
    flex: none;
  }
  .sc {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    line-height: 1.15;
  }
  .sc b {
    font-size: var(--fs-md);
  }
  .sc i {
    font-style: normal;
    font-size: 10.5px;
    color: var(--faint);
  }
  @media (max-width: 1240px) {
    .score {
      display: none;
    }
  }
</style>
