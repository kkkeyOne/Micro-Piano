// «Простые ноты»: the original calm look — gradient bars with a soft halo, sparks on hits.
import { lighten, mix, withAlpha } from './colors'
import { isBlack } from './keyboard'
import type { NoteGeo } from './notes'
import { PKind } from './particles'
import { NoteState, type Frame, type Stage } from './stage'

export function drawSimple(s: Stage, f: Frame, geo: NoteGeo[]) {
  const gl = s.gl
  const th = s.theme
  const kb = s.kb
  const W = s.w
  const hitY = s.hitY
  const R = s.rects
  const noteK = Math.max(0, s.visual.glow) * th.glow
  const keyK = Math.max(0, s.visual.key_glow ?? 1)
  const fxK = Math.max(0, s.visual.fx_glow ?? 1) * th.glow

  gl.bindFramebuffer(gl.FRAMEBUFFER, null)
  gl.viewport(0, 0, s.pxW, s.pxH)
  gl.clearColor(th.stage[0], th.stage[1], th.stage[2], 1)
  gl.clear(gl.COLOR_BUFFER_BIT)
  gl.enable(gl.BLEND)
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA)

  // lanes: shade black-key lanes, brighter line at every C
  for (let n = kb.lo; n <= kb.hi; n++) {
    const r = kb.rects[n]
    if (isBlack(n)) R.push(r.x, 0, r.w, hitY, th.lane, th.lane)
    else if (n % 12 === 0) R.push(r.x - 0.5, 0, 1, hitY, th.laneC, th.laneC)
  }
  if (f.bars && f.mode === 'fall') {
    const pps = hitY / Math.max(0.5, f.lookahead)
    for (const b of f.bars) {
      const y = hitY - (b - f.time) * pps
      if (y < -2 || y > hitY) continue
      R.push(0, y, W, 1, th.bar, th.bar)
    }
  }
  R.flush(W, s.h, s.dpr, th.additive)
  // background dust sits behind the notes
  s.pushStars(s.parts, 0.7)
  s.parts.flush(W, s.h, th.additive)

  // light beams above lit keys
  const beamH = hitY * 0.55
  for (const [n, k] of f.keys) {
    if (!kb.inRange(n) || k.amount <= 0.01) continue
    const r = kb.rects[n]
    const c = s.tint(k.tint)
    const a = 0.22 * k.amount * fxK
    R.push(r.x + r.w * 0.08, hitY - beamH, r.w * 0.84, beamH, withAlpha(c, 0), withAlpha(c, Math.min(0.5, a)))
  }

  const glowBase = 14 * noteK
  for (const g of geo) {
    const nt = g.nt
    const r = kb.rects[nt.n]
    const base = nt.hand === 1 ? th.lh : th.rh
    let c1 = lighten(base, 0.18)
    let c2 = mix(base, th.stage, 0.18)
    let glow = glowBase
    let glowA = 0.55
    let shine = 1
    switch (nt.state) {
      case NoteState.Active:
        c1 = lighten(base, 0.55)
        c2 = lighten(base, 0.15)
        glow = glowBase * 1.7
        glowA = 0.95
        break
      case NoteState.Hit:
        c1 = withAlpha(lighten(base, 0.2), 0.35)
        c2 = withAlpha(base, 0.25)
        glow = 0
        shine = 0.3
        break
      case NoteState.Missed:
        c1 = withAlpha(mix(base, th.wrong, 0.55), 0.55)
        c2 = withAlpha(mix(base, th.wrong, 0.7), 0.4)
        glow = 0
        shine = 0.2
        break
      case NoteState.Waiting: {
        const p = 0.5 + 0.5 * Math.sin((f.pulse ?? 0) * 7)
        c1 = lighten(base, 0.35 + 0.35 * p)
        glow = glowBase * (1.3 + 0.9 * p)
        glowA = 0.75 + 0.25 * p
        break
      }
      case NoteState.Ghost:
        c1 = withAlpha(base, 0.18)
        c2 = withAlpha(base, 0.1)
        glow = 0
        shine = 0
        break
    }
    if (r.black) {
      c1 = mix(c1, th.stage, 0.12)
      c2 = mix(c2, th.stage, 0.22)
    }
    R.push(g.x, g.y0, g.w, g.y1 - g.y0, c1, c2, Math.min(7, g.w * 0.32), glow, glowA * 0.6, shine)
  }

  // hit line
  R.push(0, hitY - 2, W, 2, withAlpha(th.accent, 0.55), withAlpha(th.accent, 0.9), 0, 10 * fxK, 0.35)
  const litMix = Math.min(1.15, 0.3 + 0.7 * keyK)
  s.pushKeys(f, false, litMix)
  s.pushKeys(f, true, litMix, keyK)
  // shadow line under the hit line onto the keys
  R.push(0, hitY, W, 6, withAlpha(th.edge, 0.55), withAlpha(th.edge, 0))
  R.flush(W, s.h, s.dpr, th.additive)

  // sparks
  const P = s.parts
  for (const p of s.sim.list) {
    const k = 1 - p.life / p.max
    if (p.kind === PKind.Spark) P.push(p.x, p.y, 0, 0, p.c, k * (th.additive ? 1 : 0.8), p.size * (0.4 + 0.6 * k) * 1.4, 0)
    else if (p.kind === PKind.Dust) P.push(p.x, p.y, 0, 0, p.c, k * 0.7, p.size, 0)
  }
  P.flush(W, s.h, th.additive)
}
