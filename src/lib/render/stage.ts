// WebGL2 stage: keyboard, falling / rising notes, effects. The look comes from a style
// (render/glow.ts for «Неон» and «Шлейф», render/simple.ts); geometry, particles and
// letters are shared here.
import { cssVar, lighten, mix, parseColor, type RGBA } from './colors'
import { ParticleBatch, RectBatch } from './gl'
import { KeyboardLayout, isBlack, noteName } from './keyboard'
import { GlowStyle } from './glow'
import { layoutNotes, type NoteGeo } from './notes'
import { Particles } from './particles'
import { drawSimple } from './simple'
import type { Visual } from '../types'

export const enum NoteState {
  Upcoming = 0,
  Active = 1,
  Hit = 2,
  Missed = 3,
  Waiting = 4,
  Ghost = 5,
}

export interface StageNote {
  n: number
  /** start / duration in stage seconds */
  s: number
  d: number
  hand: number
  state: NoteState
}

export type KeyTint = 'rh' | 'lh' | 'accent' | 'wrong' | 'good' | 'hint'

export interface KeyLight {
  tint: KeyTint
  /** 0..1 */
  amount: number
}

export interface Frame {
  time: number
  /** seconds visible above the keyboard */
  lookahead: number
  /** 'fall' = notes approach the keyboard; 'rise' = notes leave it upward */
  mode: 'fall' | 'rise'
  notes: StageNote[]
  keys: Map<number, KeyLight>
  bars?: number[]
  labels?: (n: number) => string | null
  keyLabels?: (n: number) => string | null
  pulse?: number
}

export interface Theme {
  stage: RGBA
  lane: RGBA
  laneC: RGBA
  bar: RGBA
  rh: RGBA
  lh: RGBA
  rhDeep: RGBA
  lhDeep: RGBA
  accent: RGBA
  wrong: RGBA
  good: RGBA
  whiteTop: RGBA
  whiteBot: RGBA
  blackTop: RGBA
  blackBot: RGBA
  edge: RGBA
  text: string
  muted: string
  glow: number
  additive: boolean
}

const DEFAULT_VISUAL: Visual = { style: 'neon', glow: 1, key_glow: 1, fx_glow: 1, fx_len: 1, sparks: 1, bg_dust: true, note_particles: true }
const SPARK_MUL = [0.4, 1, 2]
const MONO = "'JetBrains Mono Variable', ui-monospace, monospace"

/** Letter chips: smallest readable size, whatever the window. */
export function chipFont(whiteW: number) {
  return Math.round(Math.max(12, Math.min(19, whiteW * 0.42)))
}

export class Stage {
  gl: WebGL2RenderingContext
  private label: CanvasRenderingContext2D
  rects: RectBatch
  parts: ParticleBatch
  sim = new Particles()
  private glowStyle: GlowStyle | null = null
  private glowFailed = false
  theme!: Theme
  visual: Visual = DEFAULT_VISUAL
  oled = false
  w = 1
  h = 1
  dpr = 1
  pxW = 1
  pxH = 1
  time = 0
  kb = new KeyboardLayout()
  keyboardH = 110
  hitY = 0
  private last = performance.now()
  private geo: NoteGeo[] = []
  private emitAcc = new Map<number, number>()

  constructor(
    private glCanvas: HTMLCanvasElement,
    private labelCanvas: HTMLCanvasElement,
  ) {
    const gl = glCanvas.getContext('webgl2', { antialias: false, premultipliedAlpha: true, alpha: false })
    if (!gl) throw new Error('WebGL2 unavailable')
    this.gl = gl
    this.label = labelCanvas.getContext('2d')!
    this.rects = new RectBatch(gl)
    this.parts = new ParticleBatch(gl)
    this.readTheme()
  }

  readTheme() {
    const c = (n: string) => parseColor(cssVar(n))
    const themeName = document.documentElement.dataset.theme
    this.oled = themeName === 'oled'
    this.theme = {
      stage: c('--stage'),
      lane: c('--lane'),
      laneC: c('--lane-c'),
      bar: c('--bar-line'),
      rh: c('--rh'),
      lh: c('--lh'),
      rhDeep: c('--rh-deep'),
      lhDeep: c('--lh-deep'),
      accent: c('--accent'),
      wrong: c('--wrong'),
      good: c('--good'),
      whiteTop: c('--key-white-top'),
      whiteBot: c('--key-white-bot'),
      blackTop: c('--key-black-top'),
      blackBot: c('--key-black-bot'),
      edge: c('--key-edge'),
      text: cssVar('--text').trim(),
      muted: cssVar('--muted').trim(),
      glow: parseFloat(cssVar('--glow')) || 1,
      additive: themeName !== 'light',
    }
  }

  setVisual(v: Visual) {
    this.visual = { ...DEFAULT_VISUAL, ...v }
  }

  setRange(lo: number, hi: number) {
    this.kb.set(lo, hi, this.w)
    this.layoutKeyboard()
  }

  /** Keys keep their proportions at any window size: the keyboard's height follows the
   *  width of a white key (wide windows used to get short, squashed keys). */
  private layoutKeyboard() {
    const want = this.kb.whiteW * 4.2
    this.keyboardH = Math.max(84, Math.min(want, this.h * 0.3, 340))
    this.hitY = this.h - this.keyboardH
  }

  resize() {
    const r = this.glCanvas.getBoundingClientRect()
    this.dpr = Math.min(window.devicePixelRatio || 1, 2)
    this.w = Math.max(1, r.width)
    this.h = Math.max(1, r.height)
    for (const cv of [this.glCanvas, this.labelCanvas]) {
      cv.width = Math.round(this.w * this.dpr)
      cv.height = Math.round(this.h * this.dpr)
    }
    this.pxW = this.glCanvas.width
    this.pxH = this.glCanvas.height
    this.kb.set(this.kb.lo, this.kb.hi, this.w)
    this.layoutKeyboard()
  }

  /** «Неон» and «Шлейф» share the glow renderer; «Простые ноты» doesn't use it. */
  private get glowOn() {
    return this.visual.style !== 'simple' && !this.glowFailed
  }

  /** Throw sparks off a key (a note was hit / pressed). */
  burst(note: number, hand: number | KeyTint, strength = 1) {
    if (!this.kb.inRange(note)) return
    const r = this.kb.rects[note]
    const c = typeof hand === 'number' ? (hand === 1 ? this.theme.lh : this.theme.rh) : this.tint(hand)
    const mul = SPARK_MUL[this.visual.sparks] ?? 1
    const fx = this.visual.fx_len
    const cx = r.x + r.w / 2
    if (this.glowOn) {
      // a soft puff of glitter, not a firework: reach grows a little with the window but is capped.
      // «Длительность эффекта» doesn't touch it — only the rising dust/haze below.
      const reach = Math.min(130, Math.max(45, this.hitY * 0.17)) * (0.75 + 0.25 * strength)
      this.sim.splash(cx, this.hitY - 3, r.w * 0.8, c, Math.round((14 + 12 * strength) * mul), reach, 1.05)
      this.sim.dust(cx, this.hitY - 2, r.w, c, Math.round(5 * mul * strength), this.hitY * 0.28 * fx, 1.5 * fx)
      this.sim.flare(cx, this.hitY - 3, c, r.w * 1.8, 0.28)
    } else {
      this.sim.sparks(cx, this.hitY - 2, r.w * 0.6, c, Math.round((10 + 14 * strength) * mul), 60 + 240 * strength, 0.9, 4)
    }
  }

  tint(t: KeyTint): RGBA {
    const th = this.theme
    switch (t) {
      case 'rh':
        return th.rh
      case 'lh':
        return th.lh
      case 'wrong':
        return th.wrong
      case 'good':
        return th.good
      case 'hint':
        return mix(th.accent, th.whiteBot, 0.55)
      default:
        return th.accent
    }
  }

  /** Neon: a steady trickle of dust rises from every key that sounds. */
  private emitHeld(f: Frame, dt: number) {
    if (!this.glowOn) return
    const mul = SPARK_MUL[this.visual.sparks] ?? 1
    const fx = this.visual.fx_len
    for (const [n, k] of f.keys) {
      if (k.tint === 'hint' || k.tint === 'wrong' || k.amount < 0.3 || !this.kb.inRange(n)) continue
      let acc = (this.emitAcc.get(n) ?? 0) + dt * 16 * mul * k.amount
      const r = this.kb.rects[n]
      const c = this.tint(k.tint)
      while (acc >= 1) {
        acc -= 1
        this.sim.dust(r.x + r.w / 2, this.hitY - 2, r.w * (f.mode === 'rise' ? 1.8 : 0.8), c, 1, this.hitY * 0.3 * fx, 1.6 * fx)
      }
      this.emitAcc.set(n, acc)
    }
    for (const n of this.emitAcc.keys()) if (!f.keys.has(n)) this.emitAcc.delete(n)
  }

  /** «Шлейф»: falling notes shed sparkles from their sides. */
  private emitFalling(geo: NoteGeo[], f: Frame, dt: number) {
    if (this.visual.style !== 'trail' || !this.visual.note_particles || this.glowFailed) return
    const th = this.theme
    const mul = SPARK_MUL[this.visual.sparks] ?? 1
    const life = 0.9 * Math.sqrt(this.visual.fx_len)
    const fall = f.mode === 'fall'
    for (const g of geo) {
      const st = g.nt.state
      if (st === NoteState.Hit || st === NoteState.Ghost || st === NoteState.Missed) continue
      const h = g.y1 - g.y0
      const want = (5 + h / 22) * mul * dt
      let n = Math.floor(want)
      if (Math.random() < want - n) n++
      if (!n) continue
      const c = g.nt.hand === 1 ? th.lh : th.rh
      this.sim.motes(g.x, g.y0, g.w, h, fall ? g.y0 : g.y1, c, n, life)
    }
  }

  /** Background star dust, behind the notes. */
  pushStars(P: ParticleBatch, k = 1) {
    if (!this.visual.bg_dust) return
    const t = this.time
    for (const s of this.sim.stars) {
      if (s.y > this.hitY) continue
      const a = s.a * k * (0.55 + 0.45 * Math.sin(t * s.tw + s.ph))
      P.push(s.x, s.y, 0, 0, s.c, a, s.size, 0)
    }
  }

  /** White or black keys, tinted by their light. `litMix` = how much the light colours the key itself,
   *  `halo` = soft glow around lit black keys («Простые ноты»). */
  pushKeys(f: Frame, black: boolean, litMix: number, halo = 0) {
    const th = this.theme
    const kb = this.kb
    const kTop = this.hitY
    const kh = this.keyboardH
    const R = this.rects
    if (!black) {
      // keyboard bed: shows through the gaps between white keys as seams
      R.push(0, kTop, this.w, kh, th.edge, th.edge)
      for (let n = kb.lo; n <= kb.hi; n++) {
        if (isBlack(n)) continue
        const r = kb.rects[n]
        const light = f.keys.get(n)
        let top = th.whiteTop
        let bot = th.whiteBot
        if (light && light.amount > 0.01) {
          const c = this.tint(light.tint)
          top = mix(th.whiteTop, lighten(c, 0.25), 0.85 * light.amount * litMix)
          bot = mix(th.whiteBot, c, 0.95 * light.amount * litMix)
        }
        R.push(r.x + 0.5, kTop, r.w - 1, kh, top, bot, 4, 0, 0, 0.5)
      }
      return
    }
    const bh = kh * 0.62
    for (let n = kb.lo; n <= kb.hi; n++) {
      if (!isBlack(n)) continue
      const r = kb.rects[n]
      const light = f.keys.get(n)
      let top = th.blackTop
      let bot = th.blackBot
      const lit = !!light && light.amount > 0.01
      if (lit) {
        const c = this.tint(light.tint)
        top = mix(th.blackTop, lighten(c, 0.2), 0.9 * light.amount * litMix)
        bot = mix(th.blackBot, c, 0.8 * light.amount * litMix)
      }
      R.push(r.x, kTop, r.w, bh, top, bot, 3, lit && halo > 0 ? 6 * th.glow * Math.min(1.5, halo) : 0, 0.3 * (light?.amount ?? 0), 0.7)
    }
  }

  draw(f: Frame) {
    const now = performance.now()
    const dt = Math.min(0.05, (now - this.last) / 1000)
    this.last = now
    this.time += dt
    const pps = this.hitY / Math.max(0.5, f.lookahead)
    this.sim.update(dt)
    if (this.visual.bg_dust) this.sim.updateStars(dt, this.w, this.hitY, this.theme.accent)
    this.emitHeld(f, dt)
    const minH = f.labels ? chipFont(this.kb.whiteW) + 10 : 6
    const geo = layoutNotes(f, this.kb, this.hitY, pps, minH, this.geo)
    this.emitFalling(geo, f, dt)

    if (this.glowOn) {
      try {
        if (!this.glowStyle) this.glowStyle = new GlowStyle(this.gl)
        this.glowStyle.draw(this, f, geo, this.visual.style === 'trail' ? 'trail' : 'neon')
      } catch (e) {
        // a GPU that can't run the glow shaders still gets notes
        console.error('glow style failed, using simple notes', e)
        this.glowFailed = true
        this.rects.reset()
        this.parts.q.n = 0
        drawSimple(this, f, geo)
      }
    } else drawSimple(this, f, geo)
    this.drawLabels(f, geo)
  }

  private drawLabels(f: Frame, geo: NoteGeo[]) {
    const ctx = this.label
    const kb = this.kb
    ctx.setTransform(this.dpr, 0, 0, this.dpr, 0, 0)
    ctx.clearRect(0, 0, this.w, this.h)
    ctx.textAlign = 'center'
    ctx.textBaseline = 'middle'
    // octave names on C keys
    ctx.font = `600 ${Math.max(9, Math.min(16, kb.whiteW * 0.3))}px ${MONO}`
    ctx.fillStyle = 'rgba(20,26,42,0.55)'
    for (let n = kb.lo; n <= kb.hi; n++) {
      if (n % 12 !== 0) continue
      const r = kb.rects[n]
      ctx.fillText(noteName(n), r.x + r.w / 2, this.h - Math.max(12, this.keyboardH * 0.08))
    }
    // keycap letters on the keys
    if (f.keyLabels && kb.whiteW >= 12) {
      const baseFs = Math.max(11, Math.min(20, kb.whiteW * 0.4))
      for (let n = kb.lo; n <= kb.hi; n++) {
        const lab = f.keyLabels(n)
        if (!lab) continue
        const r = kb.rects[n]
        const short = lab.startsWith('Ctrl+') ? '^' + lab.slice(5) : lab
        const fs = r.black && short.length > 1 ? Math.max(9, Math.round(baseFs * 0.72)) : Math.round(baseFs)
        ctx.font = `800 ${fs}px ${MONO}`
        if (r.black) {
          ctx.fillStyle = 'rgba(240,244,252,0.95)'
          ctx.fillText(short, r.x + r.w / 2, this.hitY + this.keyboardH * 0.62 - 12)
        } else {
          ctx.fillStyle = 'rgba(14,18,30,0.88)'
          ctx.fillText(short, r.x + r.w / 2, this.h - Math.max(30, this.keyboardH * 0.22))
        }
      }
    }
    // letters on notes: a white chip at the note's timing edge
    if (f.labels && kb.whiteW >= 8) {
      const fs = chipFont(kb.whiteW)
      const ch = fs + 6
      ctx.font = `800 ${fs}px ${MONO}`
      const fall = f.mode === 'fall'
      // «Шлейф»: a bare white letter with a dark outline; otherwise a white chip
      const bare = this.visual.style === 'trail' && !this.glowFailed
      ctx.lineJoin = 'round'
      for (const g of geo) {
        const nt = g.nt
        if (nt.state === NoteState.Hit) continue
        const lab = f.labels(nt.n)
        if (!lab) continue
        const text = lab.startsWith('Ctrl+') ? '^' + lab.slice(5) : lab
        const tw = ctx.measureText(text).width
        const cw = Math.max(g.w - 2, tw + 8, ch * 0.8)
        const cx = g.x + g.w / 2
        // fall: sits on the bottom edge (stays on the hit line while the note sounds)
        const cyTop = fall ? Math.min(g.bot, this.hitY) - 2 - ch : Math.max(g.top, -ch) + 2
        if (cyTop + ch < 0 || cyTop > this.hitY) continue
        let dim = nt.state === NoteState.Ghost ? 0.45 : nt.state === NoteState.Missed ? 0.6 : 1
        // a sounding note sinking into the line: its chip fades out instead of piling up
        if (fall && g.bot > this.hitY) dim *= Math.max(0, Math.min(1, (g.y1 - g.y0 - 4) / (ch * 0.8)))
        if (dim <= 0.02) continue
        ctx.globalAlpha = dim
        if (bare) {
          ctx.lineWidth = Math.max(3, fs * 0.28)
          ctx.strokeStyle = 'rgba(2,4,10,0.9)'
          ctx.strokeText(text, cx, cyTop + ch / 2 + 0.5)
          ctx.fillStyle = '#ffffff'
          ctx.fillText(text, cx, cyTop + ch / 2 + 0.5)
          continue
        }
        ctx.beginPath()
        ctx.roundRect(cx - cw / 2, cyTop, cw, ch, Math.min(6, ch * 0.32))
        ctx.fillStyle = 'rgba(248,250,255,0.96)'
        ctx.fill()
        ctx.fillStyle = '#0b1020'
        ctx.fillText(text, cx, cyTop + ch / 2 + 0.5)
      }
      ctx.globalAlpha = 1
    }
  }

  destroy() {
    this.glowStyle?.destroy()
    this.rects.destroy()
    this.parts.destroy()
    // free the GPU context right away (style previews come and go)
    this.gl.getExtension('WEBGL_lose_context')?.loseContext()
  }
}
