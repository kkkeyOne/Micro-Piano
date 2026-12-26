export type RGBA = [number, number, number, number]

let ctx: CanvasRenderingContext2D | null = null

/** Parse any CSS colour into linear-ish 0..1 RGBA (sRGB values, not linearised). */
export function parseColor(css: string, fallback: RGBA = [1, 0, 1, 1]): RGBA {
  if (!ctx) ctx = document.createElement('canvas').getContext('2d')
  if (!ctx) return fallback
  ctx.fillStyle = '#000'
  ctx.fillStyle = css.trim()
  const v = ctx.fillStyle as string
  if (v.startsWith('#')) {
    const h = v.slice(1)
    const r = parseInt(h.slice(0, 2), 16) / 255
    const g = parseInt(h.slice(2, 4), 16) / 255
    const b = parseInt(h.slice(4, 6), 16) / 255
    return [r, g, b, 1]
  }
  const m = v.match(/rgba?\(([^)]+)\)/)
  if (m) {
    const p = m[1].split(',').map((x) => parseFloat(x))
    return [p[0] / 255, p[1] / 255, p[2] / 255, p.length > 3 ? p[3] : 1]
  }
  return fallback
}

export function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name)
}

export function mix(a: RGBA, b: RGBA, t: number): RGBA {
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

export function withAlpha(c: RGBA, a: number): RGBA {
  return [c[0], c[1], c[2], a]
}

export function lighten(c: RGBA, t: number): RGBA {
  return mix(c, [1, 1, 1, c[3]], t)
}
