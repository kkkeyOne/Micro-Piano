<script lang="ts">
  import { onMount } from 'svelte'
  import { app } from './state.svelte'
  import { t } from './i18n.svelte'
  import { Stage, type Frame } from './render/stage'

  let {
    frame,
    lo = 21,
    hi = 108,
    onready,
    onkey,
  }: {
    frame: (dt: number) => Frame
    lo?: number
    hi?: number
    onready?: (s: Stage) => void
    onkey?: (note: number, on: boolean) => void
  } = $props()

  let wrap: HTMLDivElement
  let glc: HTMLCanvasElement
  let lc: HTMLCanvasElement
  let stage: Stage | null = null
  let failed = $state<string | null>(null)
  let mouseNote: number | null = null

  onMount(() => {
    try {
      stage = new Stage(glc, lc)
    } catch (e) {
      failed = String(e)
      return
    }
    stage.resize()
    stage.setRange(lo, hi)
    if (app.config.visual) stage.setVisual($state.snapshot(app.config.visual))
    onready?.(stage)
    const ro = new ResizeObserver(() => stage?.resize())
    ro.observe(wrap)
    let raf = 0
    let last = performance.now()
    const loop = (now: number) => {
      const dt = Math.min(0.1, (now - last) / 1000)
      last = now
      if (stage) stage.draw(frame(dt))
      raf = requestAnimationFrame(loop)
    }
    raf = requestAnimationFrame(loop)
    return () => {
      cancelAnimationFrame(raf)
      ro.disconnect()
      stage?.destroy()
      stage = null
    }
  })

  $effect(() => {
    stage?.setRange(lo, hi)
  })

  // note style and effects (Settings → «Вид»)
  $effect(() => {
    const v = $state.snapshot(app.config.visual)
    if (v) stage?.setVisual(v)
  })

  // re-read colours when theme or palette change
  $effect(() => {
    void app.config.theme
    void app.config.accent
    requestAnimationFrame(() => stage?.readTheme())
  })

  function keyAt(e: PointerEvent): number | null {
    if (!stage) return null
    const r = glc.getBoundingClientRect()
    const y = e.clientY - r.top
    if (y < stage.hitY) return null
    return stage.kb.hit(e.clientX - r.left, (y - stage.hitY) / stage.keyboardH)
  }
  function down(e: PointerEvent) {
    const n = keyAt(e)
    if (n === null || !onkey) return
    ;(e.target as HTMLElement).setPointerCapture(e.pointerId)
    mouseNote = n
    onkey(n, true)
  }
  function move(e: PointerEvent) {
    if (mouseNote === null || !onkey) return
    const n = keyAt(e)
    if (n !== null && n !== mouseNote) {
      onkey(mouseNote, false)
      mouseNote = n
      onkey(n, true)
    }
  }
  function up() {
    if (mouseNote !== null && onkey) onkey(mouseNote, false)
    mouseNote = null
  }
</script>

<div class="stage" bind:this={wrap}>
  <canvas bind:this={glc} class="gl" onpointerdown={down} onpointermove={move} onpointerup={up} onpointercancel={up}></canvas>
  <canvas bind:this={lc} class="labels"></canvas>
  {#if failed}<div class="fail">{t('app.webgl_fail', { err: failed })}</div>{/if}
</div>

<style>
  .stage {
    position: absolute;
    inset: 0;
    background: var(--stage);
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
    color: var(--wrong);
  }
</style>
