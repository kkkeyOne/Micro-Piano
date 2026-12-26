<script lang="ts">
  // Compact floating app-volume slider tucked under the top bar (top-right).
  // Subtle and translucent at rest; becomes solid and lifts forward on hover/drag.
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import Icon from './Icon.svelte'

  let dragging = $state(false)
  let prevVol = 0.8

  const muted = $derived(!(app.config.piano_sound ?? true) || app.config.volume <= 0.005)
  const pct = $derived(muted ? 0 : Math.min(100, Math.round(app.config.volume * 100)))

  $effect(() => {
    if (app.config.volume > 0.02) prevVol = Math.min(1, app.config.volume)
  })

  function setPct(next: number) {
    const clamped = Math.max(0, Math.min(100, Math.round(next)))
    app.update((c) => {
      c.volume = clamped / 100
      if (clamped > 0 && !c.piano_sound) c.piano_sound = true
    })
  }

  function toggleMute() {
    app.update((c) => {
      if (!(c.piano_sound ?? true) || c.volume <= 0.005) {
        c.piano_sound = true
        if (c.volume <= 0.005) c.volume = prevVol || 0.8
      } else {
        c.piano_sound = false
      }
    })
  }

  function onDown() {
    dragging = true
    const up = () => {
      dragging = false
      window.removeEventListener('pointerup', up)
      window.removeEventListener('pointercancel', up)
    }
    window.addEventListener('pointerup', up)
    window.addEventListener('pointercancel', up)
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault()
    const base = muted ? 0 : Math.min(100, Math.round(app.config.volume * 100))
    setPct(base + (e.deltaY < 0 ? 5 : -5))
  }
</script>

<div class="qvol" class:active={dragging} onwheel={onWheel}>
  <button
    type="button"
    class="mute"
    class:off={muted}
    aria-label={muted ? t('vol.unmute') : t('vol.mute')}
    title={muted ? t('vol.unmute') : t('vol.mute')}
    onclick={toggleMute}
  >
    <Icon name={muted ? 'voloff' : 'vol'} size={15} />
  </button>
  <input
    type="range"
    min="0"
    max="100"
    step="1"
    value={pct}
    style="--p:{pct}%"
    aria-label={t('vol.label')}
    onpointerdown={onDown}
    oninput={(e) => setPct(parseFloat((e.target as HTMLInputElement).value))}
  />
  <span class="pct mono">{pct}%</span>
</div>

<style>
  .qvol {
    position: absolute;
    top: 12px;
    right: 16px;
    z-index: 15;
    display: flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 10px 0 6px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--surface) 78%, transparent);
    border: 1px solid var(--line);
    backdrop-filter: blur(8px);
    opacity: 0.34;
    transform: translateY(0) scale(0.96);
    transform-origin: top right;
    transition:
      opacity 0.2s var(--ease),
      transform 0.22s var(--ease),
      box-shadow 0.22s var(--ease),
      background 0.2s var(--ease),
      border-color 0.2s var(--ease);
  }
  .qvol:hover,
  .qvol:focus-within,
  .qvol.active {
    opacity: 1;
    transform: translateY(2px) scale(1.04);
    background: color-mix(in srgb, var(--surface) 95%, transparent);
    border-color: var(--line-strong);
    box-shadow: 0 10px 28px rgb(0 0 0 / 0.52);
  }
  .mute {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--text);
    flex: none;
    transition:
      color 0.15s,
      background 0.15s;
  }
  .mute:hover {
    background: var(--surface-3);
  }
  .mute.off {
    color: var(--muted);
  }
  input {
    width: 84px;
    appearance: none;
    height: 4px;
    border-radius: 4px;
    background: linear-gradient(90deg, var(--accent), var(--accent)) 0 0 / var(--p) 100% no-repeat, var(--surface-3);
    cursor: pointer;
    outline: none;
  }
  input::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--text);
    box-shadow: 0 0 0 2px var(--surface);
    transition: transform 0.12s var(--ease);
  }
  input:hover::-webkit-slider-thumb,
  .qvol.active input::-webkit-slider-thumb {
    transform: scale(1.15);
  }
  .pct {
    width: 34px;
    text-align: right;
    font-size: var(--fs-xs);
    font-weight: 650;
    color: var(--muted);
    user-select: none;
  }
  .qvol:hover .pct,
  .qvol.active .pct {
    color: var(--text);
  }
</style>
