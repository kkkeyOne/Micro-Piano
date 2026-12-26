// Where each note sits on the stage this frame. Shared by every style and by the letters,
// so a note stretched to fit its letter looks the same everywhere.
import type { KeyboardLayout } from './keyboard'
import type { Frame, StageNote } from './stage'

export interface NoteGeo {
  nt: StageNote
  x: number
  w: number
  /** top / bottom as laid out (after stretching short notes), not clipped to the stage */
  top: number
  bot: number
  /** drawn part, clipped to the area above the keys */
  y0: number
  y1: number
  /** free px behind the note (above it when falling) before the next note on the same key */
  gap: number
}

/**
 * Lay out the visible notes. Notes shorter than `minH` px grow away from their timing edge
 * (in 'fall' mode the bottom edge is the moment to press, so they grow upward), but stop
 * 2 px before the next note on the same key.
 */
export function layoutNotes(f: Frame, kb: KeyboardLayout, hitY: number, pps: number, minH: number, out: NoteGeo[]): NoteGeo[] {
  out.length = 0
  const ns = f.notes
  // nearest neighbour on the same key: later note for 'fall', later note for 'rise' too
  // (walk backwards so `next` holds the following start on each key)
  const next = new Map<number, number>()
  const nextS: number[] = new Array(ns.length)
  for (let i = ns.length - 1; i >= 0; i--) {
    const n = ns[i]
    nextS[i] = next.get(n.n) ?? Infinity
    next.set(n.n, n.s)
  }
  const t = f.time
  for (let i = 0; i < ns.length; i++) {
    const nt = ns[i]
    if (!kb.inRange(nt.n)) continue
    let top: number
    let bot: number
    let gap = Infinity
    if (f.mode === 'fall') {
      bot = hitY - (nt.s - t) * pps
      top = bot - nt.d * pps
      if (bot - top < minH) {
        let want = bot - minH
        if (nextS[i] !== Infinity) want = Math.max(want, hitY - (nextS[i] - t) * pps + 2)
        top = Math.min(top, want)
      }
      if (nextS[i] !== Infinity) gap = top - (hitY - (nextS[i] - t) * pps)
    } else {
      const end = Math.min(t, nt.s + nt.d)
      bot = hitY - (t - end) * pps
      top = hitY - (t - nt.s) * pps
      if (bot - top < minH) {
        let want = Math.min(hitY, top + minH)
        // a newer press on the same key rises right behind this one
        if (nextS[i] !== Infinity) want = Math.min(want, hitY - (t - nextS[i]) * pps - 2)
        bot = Math.max(bot, want)
      }
      if (nextS[i] !== Infinity) gap = hitY - (t - nextS[i]) * pps - bot
    }
    if (bot < -20 || top > hitY + 2) continue
    const y0 = Math.max(top, -40)
    const y1 = Math.min(bot, hitY) - 1.5
    if (y1 - y0 < 1) continue
    const r = kb.rects[nt.n]
    const pad = r.black ? 1 : Math.max(1.5, r.w * 0.08)
    out.push({ nt, x: r.x + pad, w: r.w - pad * 2, top, bot, y0, y1, gap })
  }
  return out
}
