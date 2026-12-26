// Learning session: playback clock, wait mode, scoring, accompaniment.
import { api } from './api'
import { NoteState } from './render/stage'
import type { LearnConfig, NoteEvent, Song, SongNote } from './types'

interface Step {
  t: number
  /** indices into song.notes of the notes the player must play */
  notes: number[]
  pressed: Set<number>
  done: boolean
}

export interface Score {
  hit: number
  missed: number
  wrong: number
  streak: number
  best: number
}

const CHORD_WINDOW = 0.06
const EARLY = 0.32
const FREE_WINDOW = 0.2

export class Lesson {
  song = $state<Song | null>(null)
  playing = $state(false)
  waiting = $state(false)
  finished = $state(false)
  /** reactive copy of the clock for the UI, refreshed ~20×/s */
  uiTime = $state(0)
  score = $state<Score>({ hit: 0, missed: 0, wrong: 0, streak: 0, best: 0 })
  waitingFor = $state<number[]>([])

  /** song clock (seconds); not reactive */
  t = 0
  states: Uint8Array = new Uint8Array(0)
  steps: Step[] = []
  stepIdx = 0
  private cfg!: LearnConfig
  private sounding = new Map<number, number>() // note index → off time
  private nextAuto = 0
  private nextBeat = 0
  private beats: { t: number; bar: boolean }[] = []
  private uiTick = 0
  /** keys that flashed wrong recently: note → until (performance.now ms) */
  wrongFlash = new Map<number, number>()
  /** notes the user got right, for sparks: consumed by the view */
  sparks: { n: number; hand: number }[] = []

  load(song: Song, cfg: LearnConfig) {
    this.stopSound()
    // single-track songs: split hands by pitch
    if (song.tracks.length < 2) for (const n of song.notes) n.hand = n.n < cfg.split_note ? 1 : 0
    this.song = song
    this.cfg = cfg
    this.beats = [...song.bars.map((t) => ({ t, bar: true })), ...song.beats.map((t) => ({ t, bar: false }))].sort((a, b) => a.t - b.t)
    this.rebuild()
    this.restart()
  }

  setConfig(cfg: LearnConfig) {
    const handsChanged = !this.cfg || this.cfg.hands !== cfg.hands || this.cfg.mode !== cfg.mode
    this.cfg = cfg
    if (handsChanged && this.song) {
      const t = this.t
      this.rebuild()
      this.seek(t)
    }
  }

  practiced(n: SongNote): boolean {
    if (this.cfg.mode === 'listen') return false
    if (this.cfg.hands === 'both') return true
    return this.cfg.hands === 'right' ? n.hand === 0 : n.hand === 1
  }

  private rebuild() {
    const s = this.song
    if (!s) return
    this.states = new Uint8Array(s.notes.length)
    this.steps = []
    let cur: Step | null = null
    s.notes.forEach((n, i) => {
      if (!this.practiced(n) || n.n < 21 || n.n > 108) return
      if (!cur || n.s - cur.t > CHORD_WINDOW) {
        cur = { t: n.s, notes: [], pressed: new Set(), done: false }
        this.steps.push(cur)
      }
      cur.notes.push(i)
    })
  }

  get duration() {
    return this.song?.duration ?? 0
  }

  get startTime() {
    const first = this.song?.notes[0]?.s ?? 0
    return Math.min(0, first - 2)
  }

  restart() {
    this.seek(this.startTime)
    this.score = { hit: 0, missed: 0, wrong: 0, streak: 0, best: 0 }
    this.finished = false
  }

  seek(t: number) {
    this.stopSound()
    const s = this.song
    if (!s) return
    this.t = Math.max(this.startTime, Math.min(t, this.duration))
    this.uiTime = this.t
    for (let i = 0; i < s.notes.length; i++) {
      const n = s.notes[i]
      this.states[i] = n.s < this.t - 0.01 ? NoteState.Hit : NoteState.Upcoming
    }
    this.stepIdx = this.steps.findIndex((st) => st.t >= this.t - 0.01)
    if (this.stepIdx < 0) this.stepIdx = this.steps.length
    for (let i = 0; i < this.steps.length; i++) {
      const st = this.steps[i]
      st.done = i < this.stepIdx
      st.pressed.clear()
    }
    this.nextAuto = s.notes.findIndex((n) => n.s >= this.t)
    if (this.nextAuto < 0) this.nextAuto = s.notes.length
    this.nextBeat = this.beats.findIndex((b) => b.t >= this.t)
    if (this.nextBeat < 0) this.nextBeat = this.beats.length
    this.waiting = false
    this.waitingFor = []
    this.finished = false
  }

  toggle() {
    if (!this.song) return
    if (this.finished) this.restart()
    this.playing = !this.playing
    if (!this.playing) this.stopSound()
  }

  pause() {
    this.playing = false
    this.stopSound()
  }

  private stopSound() {
    if (this.sounding.size) api.autoAllOff()
    this.sounding.clear()
  }

  /** Advance the clock. Called every animation frame. */
  tick(dt: number) {
    const s = this.song
    if (!s) return
    const cfg = this.cfg
    const prev = this.t
    if (this.playing) {
      let next = this.t + dt * cfg.speed
      const step = this.steps[this.stepIdx]
      if (cfg.mode === 'wait' && step && next >= step.t) {
        next = step.t
        if (!this.waiting) {
          this.waiting = true
          this.waitingFor = step.notes.filter((i) => !step.pressed.has(s.notes[i].n)).map((i) => s.notes[i].n)
          for (const i of step.notes) if (this.states[i] === NoteState.Upcoming) this.states[i] = NoteState.Waiting
        }
      } else if (this.waiting) {
        this.waiting = false
        this.waitingFor = []
      }
      this.t = next
      if (this.t >= this.duration + 0.5) {
        this.playing = false
        this.finished = true
        this.stopSound()
      }
    }

    // free mode: notes that went past unplayed are misses
    if (cfg.mode === 'free') {
      while (this.stepIdx < this.steps.length && this.steps[this.stepIdx].t < this.t - FREE_WINDOW) {
        const st = this.steps[this.stepIdx]
        for (const i of st.notes) {
          if (!st.pressed.has(s.notes[i].n)) {
            this.states[i] = NoteState.Missed
            this.score.missed++
            this.score.streak = 0
          }
        }
        st.done = true
        this.stepIdx++
      }
    }

    // accompaniment / listen mode
    if (this.playing && this.t > prev) {
      while (this.nextAuto < s.notes.length && s.notes[this.nextAuto].s <= this.t) {
        const i = this.nextAuto++
        const n = s.notes[i]
        const auto = cfg.mode === 'listen' || (!this.practiced(n) && cfg.play_other_hand)
        if (auto) {
          api.autoNote(true, n.n, Math.max(30, n.v))
          this.sounding.set(i, n.s + n.d)
          this.states[i] = NoteState.Active
          // auto-played notes splash too, like in the style preview
          this.sparks.push({ n: n.n, hand: n.hand })
        } else if (!this.practiced(n)) {
          this.states[i] = NoteState.Active
          this.sounding.set(i, n.s + n.d)
        }
      }
      for (const [i, off] of this.sounding) {
        if (this.t >= off) {
          const n = s.notes[i]
          if (cfg.mode === 'listen' || cfg.play_other_hand) api.autoNote(false, n.n, 0)
          this.sounding.delete(i)
          this.states[i] = NoteState.Hit
        }
      }
      if (cfg.metronome) {
        while (this.nextBeat < this.beats.length && this.beats[this.nextBeat].t <= this.t) {
          const b = this.beats[this.nextBeat++]
          if (b.t > prev - 0.05) api.click(b.bar ? 1760 : 1180, b.bar ? 0.22 : 0.13)
        }
      } else {
        while (this.nextBeat < this.beats.length && this.beats[this.nextBeat].t <= this.t) this.nextBeat++
      }
    }

    // practiced notes being held right now look "active"
    if (++this.uiTick % 3 === 0) this.uiTime = this.t
  }

  /** A note the player produced (mic / MIDI / keyboard). */
  input(e: NoteEvent) {
    const s = this.song
    if (!s || !e.on || this.cfg.mode === 'listen') return
    if (this.cfg.mode === 'wait') {
      const st = this.steps[this.stepIdx]
      if (!st) return
      const near = this.waiting || st.t - this.t <= EARLY
      const idx = st.notes.find((i) => s.notes[i].n === e.note)
      if (near && idx !== undefined) {
        if (!st.pressed.has(e.note)) {
          st.pressed.add(e.note)
          this.states[idx] = NoteState.Active
          this.sparks.push({ n: e.note, hand: s.notes[idx].hand })
        }
        this.waitingFor = st.notes.filter((i) => !st.pressed.has(s.notes[i].n)).map((i) => s.notes[i].n)
        if (st.notes.every((i) => st.pressed.has(s.notes[i].n))) {
          for (const i of st.notes) this.states[i] = NoteState.Hit
          this.score.hit += st.notes.length
          this.score.streak += 1
          this.score.best = Math.max(this.score.best, this.score.streak)
          st.done = true
          this.stepIdx++
          this.waiting = false
          this.waitingFor = []
          if (!this.playing && !this.finished) this.playing = true
        }
      } else if (near || this.waiting) {
        this.wrong(e.note)
      }
      return
    }
    // free mode: closest unplayed practiced note of that pitch
    let best = -1
    let bestD = FREE_WINDOW
    for (let k = Math.max(0, this.stepIdx - 2); k < Math.min(this.steps.length, this.stepIdx + 4); k++) {
      const st = this.steps[k]
      for (const i of st.notes) {
        const n = s.notes[i]
        if (n.n !== e.note || st.pressed.has(n.n)) continue
        const d = Math.abs(n.s - this.t)
        if (d < bestD) {
          bestD = d
          best = i
        }
      }
    }
    if (best >= 0) {
      const st = this.steps.find((x) => x.notes.includes(best))!
      st.pressed.add(e.note)
      this.states[best] = NoteState.Hit
      this.score.hit++
      this.score.streak++
      this.score.best = Math.max(this.score.best, this.score.streak)
      this.sparks.push({ n: e.note, hand: s.notes[best].hand })
    } else if (this.playing) {
      this.wrong(e.note)
    }
  }

  private wrong(n: number) {
    this.score.wrong++
    this.score.streak = 0
    this.wrongFlash.set(n, performance.now() + 380)
  }

  get accuracy(): number {
    const total = this.score.hit + this.score.missed + this.score.wrong
    return total ? this.score.hit / total : 1
  }

  get progress(): number {
    if (!this.song || this.duration <= 0) return 0
    return Math.max(0, Math.min(1, this.uiTime / this.duration))
  }
}
