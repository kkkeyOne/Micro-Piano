<script lang="ts">
  // A few notes falling on a short keyboard, looping: shows what a note style looks like.
  import { onMount } from 'svelte'
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { NoteState, Stage, type Frame, type KeyLight, type StageNote } from '../render/stage'
  import type { Visual } from '../types'

  let { style }: { style: Visual['style'] } = $props()

  let glc: HTMLCanvasElement
  let lc: HTMLCanvasElement
  let failed = $state(false)

  const LOOP = 4.4
  const SONG = [
    { n: 60, s: 0.45, d: 0.55, hand: 1 },
    { n: 64, s: 1.1, d: 0.9, hand: 0 },
    { n: 67, s: 1.95, d: 0.3, hand: 0 },
    { n: 62, s: 2.45, d: 1.05, hand: 1 },
    { n: 65, s: 3.35, d: 0.35, hand: 0 },
    { n: 69, s: 3.7, d: 0.5, hand: 0 },
  ]

  onMount(() => {
    let stage: Stage
    try {
      stage = new Stage(glc, lc)
    } catch {
      failed = true
      return
    }
    stage.resize()
    stage.setRange(55, 71)
    stage.setVisual({ ...$state.snapshot(app.config.visual), style })
    const labels = app.labels()
    const notes: StageNote[] = []
    const keys = new Map<number, KeyLight>()
    const fired = new Set<string>()
    const t0 = performance.now() / 1000
    const frame = (): Frame => {
      const t = performance.now() / 1000 - t0
      const loop = Math.floor(t / LOOP)
      notes.length = 0
      keys.clear()
      for (let k = loop - 1; k <= loop + 1; k++) {
        for (const b of SONG) {
          const s = b.s + k * LOOP
          const on = t >= s && t <= s + b.d
          if (on) {
            keys.set(b.n, { tint: b.hand === 1 ? 'lh' : 'rh', amount: 1 })
            const id = `${k}:${b.n}:${b.s}`
            if (!fired.has(id)) {
              fired.add(id)
              stage.burst(b.n, b.hand, 1)
            }
          }
          notes.push({ n: b.n, s, d: b.d, hand: b.hand, state: on ? NoteState.Active : t > s + b.d ? NoteState.Hit : NoteState.Upcoming })
        }
      }
      if (fired.size > 64) fired.clear()
      return { time: t, lookahead: 2.2, mode: 'fall', notes, keys, labels: (n) => labels[n] ?? null }
    }
    let raf = requestAnimationFrame(function loop() {
      stage.draw(frame())
      raf = requestAnimationFrame(loop)
    })
    return () => {
      cancelAnimationFrame(raf)
      stage.destroy()
    }
  })
</script>

<div class="pv">
  <canvas bind:this={glc}></canvas>
  <canvas bind:this={lc} class="labels"></canvas>
  {#if failed}<div class="fail">{t('style.preview_fail')}</div>{/if}
</div>

<style>
  .pv {
    position: relative;
    width: 100%;
    height: 100%;
    background: #05070d;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    display: block;
  }
  .labels {
    pointer-events: none;
  }
  .fail {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--faint);
    font-size: var(--fs-xs);
  }
</style>
