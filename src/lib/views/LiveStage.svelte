<script lang="ts">
  // Stage for live playing: notes rise out of the keys as you play.
  import { onMount, type Snippet } from 'svelte'
  import { app, live, onNote } from '../state.svelte'
  import { api } from '../api'
  import { NoteState, type Frame, type KeyLight, type Stage, type StageNote } from '../render/stage'
  import type { NoteEvent } from '../types'
  import StageCanvas from '../StageCanvas.svelte'

  let {
    source,
    lo,
    hi,
    keyLabels,
    left,
    right,
  }: { source: 'mic' | 'midi'; lo: number; hi: number; keyLabels?: (n: number) => string | null; left?: Snippet; right?: Snippet } = $props()

  let stage: Stage | null = null
  const notes: (StageNote & { open: boolean })[] = []
  const openIdx = new Map<number, number>()
  const now = () => performance.now() / 1000

  onMount(() => {
    return onNote((e: NoteEvent) => {
      if (e.src !== source && e.src !== 'ui') return
      const t = now()
      if (e.on) {
        const prev = openIdx.get(e.note)
        if (prev !== undefined) {
          const p = notes[prev]
          if (p) {
            p.open = false
            p.d = t - p.s
          }
        }
        notes.push({ n: e.note, s: t, d: 30, hand: e.note < 60 ? 1 : 0, state: NoteState.Active, open: true })
        openIdx.set(e.note, notes.length - 1)
        stage?.burst(e.note, e.note < 60 ? 1 : 0, Math.min(1.4, 0.4 + e.vel / 110))
      } else {
        const i = openIdx.get(e.note)
        if (i !== undefined && notes[i]) {
          notes[i].open = false
          notes[i].d = Math.max(0.05, t - notes[i].s)
          notes[i].state = NoteState.Upcoming
        }
        openIdx.delete(e.note)
      }
    })
  })

  const keys = new Map<number, KeyLight>()
  const LOOK = 3.2

  function frame(): Frame {
    const t = now()
    // forget notes that floated away; keep indices consistent
    if (notes.length > 400 || (notes.length && !notes[0].open && notes[0].s + notes[0].d < t - LOOK)) {
      let cut = 0
      while (cut < notes.length && !notes[cut].open && notes[cut].s + notes[cut].d < t - LOOK) cut++
      if (cut) {
        notes.splice(0, cut)
        for (const [k, v] of openIdx) openIdx.set(k, v - cut)
      }
    }
    for (const n of notes) if (n.open) n.d = Math.max(0.02, t - n.s)
    keys.clear()
    // what the microphone hears (faint), then what is playing (full)
    if (source === 'mic') {
      const act = live.meter.act
      for (let i = 0; i < act.length; i++) {
        const a = act[i] / 255
        if (a > 0.18) keys.set(21 + i, { tint: 'hint', amount: Math.min(0.6, a * 0.7) })
      }
    }
    for (const [n, e] of live.held) {
      if (e.src !== source && e.src !== 'ui') continue
      keys.set(n, { tint: n < 60 ? 'lh' : 'rh', amount: 1 })
    }
    return { time: t, lookahead: LOOK, mode: 'rise', notes, keys, keyLabels }
  }
</script>

<div class="live">
  <StageCanvas {frame} {lo} {hi} onready={(s) => (stage = s)} onkey={(n, on) => api.uiNote(on, n, 96)} />
  {#if left}<div class="ov left">{@render left()}</div>{/if}
  {#if right}<div class="ov right">{@render right()}</div>{/if}
</div>

<style>
  .live {
    position: relative;
    height: 100%;
    overflow: hidden;
  }
  .ov {
    position: absolute;
    top: 18px;
    z-index: 2;
  }
  .left {
    left: 18px;
  }
  .right {
    top: 56px;
    right: 18px;
  }
</style>
