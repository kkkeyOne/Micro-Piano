// Piano keyboard geometry for a note range.

export function isBlack(n: number): boolean {
  const k = n % 12
  return k === 1 || k === 3 || k === 6 || k === 8 || k === 10
}

const NAMES = ['C', 'C#', 'D', 'D#', 'E', 'F', 'F#', 'G', 'G#', 'A', 'A#', 'B']
export function noteName(n: number): string {
  return NAMES[n % 12] + (Math.floor(n / 12) - 1)
}

/** Black key offset relative to the boundary between its white neighbours (in white-key widths). */
const BLACK_OFFSET: Record<number, number> = { 1: -0.08, 3: 0.08, 6: -0.1, 8: 0, 10: 0.1 }

export interface KeyRect {
  x: number
  w: number
  black: boolean
}

export class KeyboardLayout {
  lo = 21
  hi = 108
  width = 1
  whiteW = 1
  rects: KeyRect[] = []

  constructor(lo = 21, hi = 108) {
    this.set(lo, hi, 1)
  }

  /** Snap the range so it starts and ends on white keys. */
  set(lo: number, hi: number, width: number) {
    while (isBlack(lo) && lo > 0) lo--
    while (isBlack(hi) && hi < 127) hi++
    this.lo = lo
    this.hi = hi
    this.width = width
    let whites = 0
    for (let n = lo; n <= hi; n++) if (!isBlack(n)) whites++
    this.whiteW = width / Math.max(1, whites)
    this.rects = []
    let wi = 0
    for (let n = 0; n < 128; n++) {
      if (n < lo || n > hi) {
        this.rects.push({ x: -1000, w: 0, black: isBlack(n) })
        continue
      }
      if (isBlack(n)) {
        const x = wi * this.whiteW + BLACK_OFFSET[n % 12] * this.whiteW
        const w = this.whiteW * 0.6
        this.rects.push({ x: x - w / 2, w, black: true })
      } else {
        this.rects.push({ x: wi * this.whiteW, w: this.whiteW, black: false })
        wi++
      }
    }
  }

  inRange(n: number) {
    return n >= this.lo && n <= this.hi
  }

  /** Note under an x coordinate (black keys win in the upper part). */
  hit(x: number, yFrac: number): number | null {
    if (yFrac < 0.62) {
      for (let n = this.lo; n <= this.hi; n++) {
        const r = this.rects[n]
        if (r.black && x >= r.x && x <= r.x + r.w) return n
      }
    }
    for (let n = this.lo; n <= this.hi; n++) {
      const r = this.rects[n]
      if (!r.black && x >= r.x && x < r.x + r.w) return n
    }
    return null
  }
}

/** Range that fits a set of notes, padded and at least `minSpan` semitones wide. */
export function fitRange(notes: number[], minSpan = 36): [number, number] {
  if (!notes.length) return [36, 96]
  let lo = Math.min(...notes)
  let hi = Math.max(...notes)
  lo -= 2
  hi += 2
  while (hi - lo < minSpan) {
    lo--
    hi++
  }
  lo = Math.max(21, lo)
  hi = Math.min(108, hi)
  // start on a C or F when cheap
  for (let i = 0; i < 4 && lo > 21; i++) if (lo % 12 !== 0 && lo % 12 !== 5) lo--
  return [lo, hi]
}

/** Count white keys in an inclusive MIDI range (snapping black endpoints outward like KeyboardLayout). */
export function countWhites(lo: number, hi: number): number {
  while (isBlack(lo) && lo > 0) lo--
  while (isBlack(hi) && hi < 127) hi++
  let n = 0
  for (let k = lo; k <= hi; k++) if (!isBlack(k)) n++
  return Math.max(1, n)
}

/**
 * Expand a base range to hold `wantWhites` white keys so widening the stage
 * (e.g. collapsing the song sidebar) reveals additional piano keys instead of stretching existing ones.
 * Prefers filling the 61-key region (C2..C7) first before spilling into outer 88-key octaves.
 */
export function expandRange(baseLo: number, baseHi: number, wantWhites: number): [number, number] {
  let lo = Math.max(21, baseLo)
  let hi = Math.min(108, baseHi)
  while (isBlack(lo) && lo > 21) lo--
  while (isBlack(hi) && hi < 108) hi++

  let whites = countWhites(lo, hi)
  if (whites >= wantWhites) return [lo, hi]

  const stepDown = (n: number): number | null => {
    let k = n - 1
    while (k >= 21 && isBlack(k)) k--
    return k >= 21 ? k : null
  }
  const stepUp = (n: number): number | null => {
    let k = n + 1
    while (k <= 108 && isBlack(k)) k++
    return k <= 108 ? k : null
  }

  let preferHi = true
  while (whites < wantWhites) {
    const loIn61 = lo > 36 ? stepDown(lo) : null
    const hiIn61 = hi < 96 ? stepUp(hi) : null
    let nextLo: number | null = loIn61
    let nextHi: number | null = hiIn61
    if (nextLo === null && nextHi === null) {
      nextLo = stepDown(lo)
      nextHi = stepUp(hi)
    }
    if (nextLo === null && nextHi === null) break
    if (preferHi && nextHi !== null) {
      hi = nextHi
      whites++
    } else if (!preferHi && nextLo !== null) {
      lo = nextLo
      whites++
    } else if (nextHi !== null) {
      hi = nextHi
      whites++
    } else if (nextLo !== null) {
      lo = nextLo
      whites++
    }
    preferHi = !preferHi
  }
  return [lo, hi]
}
