// CPU particle simulation shared by the stage styles: sparks, rising dust, flashes and
// the slow background star dust. Styles decide how each kind looks.
import { lighten, mix, type RGBA } from './colors'

export const enum PKind {
  Spark = 0,
  Dust = 1,
  Flare = 2,
  /** sparkles shed by a falling note: drift a little, twinkle, fade */
  Mote = 3,
  /** a hit splash grain: puffs out, brakes hard, then floats and twinkles out — no firework arcs */
  Glitter = 4,
}

export interface Particle {
  kind: PKind
  x: number
  y: number
  vx: number
  vy: number
  life: number
  max: number
  size: number
  c: RGBA
  seed: number
}

export interface Star {
  x: number
  y: number
  vy: number
  size: number
  a: number
  tw: number
  ph: number
  c: RGBA
}

const WHITE: RGBA = [1, 1, 1, 1]
const MAX = 6000

export class Particles {
  list: Particle[] = []
  stars: Star[] = []
  private starW = 0
  private starH = 0

  update(dt: number) {
    const ps = this.list
    for (let i = ps.length - 1; i >= 0; i--) {
      const p = ps[i]
      p.life += dt
      if (p.life >= p.max) {
        ps[i] = ps[ps.length - 1]
        ps.pop()
        continue
      }
      switch (p.kind) {
        case PKind.Spark:
          p.vy += 330 * dt
          p.vx *= 1 - 1.2 * dt
          break
        case PKind.Dust: {
          // floats up, slowing a little, with a lazy side-to-side drift
          p.vy *= 1 - 0.35 * dt
          p.vx = Math.sin(p.life * 2.2 + p.seed * 6.28) * 14 * (0.4 + p.seed)
          break
        }
        case PKind.Mote:
          p.vx *= 1 - 1.6 * dt
          p.vy *= 1 - 1.6 * dt
          break
        case PKind.Glitter: {
          const drag = Math.max(0, 1 - 3.4 * dt)
          p.vx = p.vx * drag + Math.sin(p.life * 2.6 + p.seed * 6.28) * 9 * dt
          // after the puff: most grains drift up, some sink a little
          p.vy = p.vy * drag + (p.seed < 0.7 ? -26 : 14) * dt
          break
        }
        case PKind.Flare:
          break
      }
      p.x += p.vx * dt
      p.y += p.vy * dt
    }
  }

  private add(p: Particle) {
    if (this.list.length < MAX) this.list.push(p)
  }

  /** Fast sparks thrown up from a point. `life` in seconds (before randomising). */
  sparks(x: number, y: number, w: number, c: RGBA, n: number, speed: number, life: number, size = 3) {
    for (let i = 0; i < n; i++) {
      const a = -Math.PI / 2 + (Math.random() - 0.5) * 1.5
      const sp = speed * (0.35 + Math.random() * 0.65)
      this.add({
        kind: PKind.Spark,
        x: x + (Math.random() - 0.5) * w,
        y,
        vx: Math.cos(a) * sp * 0.7,
        vy: Math.sin(a) * sp,
        life: 0,
        max: life * (0.5 + Math.random() * 0.7),
        size: size * (0.6 + Math.random() * 0.8),
        c: Math.random() < 0.35 ? lighten(c, 0.65) : lighten(c, 0.2),
        seed: Math.random(),
      })
    }
  }

  /** A soft splash: `n` grains puff out up to `reach` px in a wide fan, then float for about `life` s. */
  splash(x: number, y: number, w: number, c: RGBA, n: number, reach: number, life: number) {
    for (let i = 0; i < n; i++) {
      // wide fan: straight up to almost sideways, a few low ones skim along the line
      const a = -Math.PI / 2 + (Math.random() - 0.5) * (Math.random() < 0.25 ? 3 : 2.2)
      // speed that the drag (3.4/s) turns into about `d` px of travel
      const d = reach * (0.2 + 0.8 * Math.pow(Math.random(), 0.7))
      const sp = d * 3.4
      this.add({
        kind: PKind.Glitter,
        x: x + (Math.random() - 0.5) * w,
        y: y - Math.random() * 3,
        vx: Math.cos(a) * sp,
        vy: Math.sin(a) * sp,
        life: 0,
        max: life * (0.55 + Math.random() * 0.75),
        size: 1.4 + Math.random() * 2.4,
        c: Math.random() < 0.3 ? mix(c, WHITE, 0.7) : lighten(c, 0.3),
        seed: Math.random(),
      })
    }
  }

  /** Dust motes that rise `height` px over about `life` seconds. */
  dust(x: number, y: number, w: number, c: RGBA, n: number, height: number, life: number) {
    for (let i = 0; i < n; i++) {
      const max = life * (0.6 + Math.random() * 0.7)
      const h = height * (0.45 + Math.random() * 0.75)
      this.add({
        kind: PKind.Dust,
        x: x + (Math.random() - 0.5) * w,
        y: y - Math.random() * 4,
        vx: 0,
        // the drag in update() eats about 30 % of the climb
        vy: (-h / max) * 1.25,
        life: 0,
        max,
        size: 2.5 + Math.random() * 3.5,
        c: Math.random() < 0.35 ? mix(c, WHITE, 0.75) : lighten(c, 0.35),
        seed: Math.random(),
      })
    }
  }

  /** Sparkles left behind a falling note, from its sides and back edge. */
  motes(x: number, y0: number, w: number, h: number, back: number, c: RGBA, n: number, life: number) {
    for (let i = 0; i < n; i++) {
      const side = Math.random()
      let x1: number
      let y1: number
      let vx: number
      if (side < 0.55) {
        const left = Math.random() < 0.5
        x1 = x + (left ? 0 : w) + (Math.random() - 0.5) * 3
        y1 = y0 + Math.random() * h
        vx = (left ? -1 : 1) * (6 + Math.random() * 22)
      } else {
        x1 = x + Math.random() * w
        y1 = back
        vx = (Math.random() - 0.5) * 20
      }
      this.add({
        kind: PKind.Mote,
        x: x1,
        y: y1,
        vx,
        vy: (Math.random() - 0.5) * 18,
        life: 0,
        max: life * (0.5 + Math.random() * 0.8),
        size: 1.6 + Math.random() * 2.4,
        c: Math.random() < 0.25 ? mix(c, WHITE, 0.7) : lighten(c, 0.3),
        seed: Math.random(),
      })
    }
  }

  /** A short soft flash. */
  flare(x: number, y: number, c: RGBA, size: number, life: number) {
    this.add({ kind: PKind.Flare, x, y, vx: 0, vy: 0, life: 0, max: life, size, c, seed: Math.random() })
  }

  clear() {
    this.list.length = 0
  }

  /** Background star dust over the note area; regenerated when the stage size changes. */
  updateStars(dt: number, w: number, h: number, accent: RGBA) {
    if (Math.abs(w - this.starW) > 40 || Math.abs(h - this.starH) > 40) {
      this.starW = w
      this.starH = h
      const n = Math.round(Math.max(50, Math.min(220, (w * h) / 8000)))
      this.stars = []
      for (let i = 0; i < n; i++) this.stars.push(this.newStar(w, h, accent, Math.random() * h))
    }
    for (const s of this.stars) {
      s.y += s.vy * dt
      if (s.y < -4) Object.assign(s, this.newStar(w, h, accent, h + 2))
    }
  }

  private newStar(w: number, _h: number, accent: RGBA, y: number): Star {
    const big = Math.random() < 0.12
    return {
      x: Math.random() * w,
      y,
      vy: -(3 + Math.random() * 10) * (big ? 1.6 : 1),
      size: big ? 3 + Math.random() * 2.5 : 1.2 + Math.random() * 1.6,
      a: big ? 0.12 + Math.random() * 0.18 : 0.18 + Math.random() * 0.5,
      tw: 0.6 + Math.random() * 2.2,
      ph: Math.random() * 6.28,
      c: Math.random() < 0.3 ? lighten(accent, 0.5) : [0.78, 0.86, 1, 1],
    }
  }
}
