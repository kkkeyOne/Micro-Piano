import { api, inTauri, on } from './api'
import type { CalibUpdate, Config, Devices, HotkeyAction, KeySent, Meter, NoteEvent, Profile, SettingsSection, Status } from './types'

type NoteListener = (e: NoteEvent) => void

/** Notes currently sounding per source, kept outside Svelte reactivity for the renderer. */
export const live = {
  held: new Map<number, NoteEvent>(),
  listeners: new Set<NoteListener>(),
  keys: new Map<number, KeySent>(),
  keyListeners: new Set<(k: KeySent) => void>(),
  meter: { db: -90, act: [] as number[], onset: false, clip: false } as Meter,
}

class AppState {
  ready = $state(false)
  error = $state<string | null>(null)
  config = $state<Config>(null as unknown as Config)
  status = $state<Status | null>(null)
  devices = $state<Devices | null>(null)
  profiles = $state<Profile[]>([])
  labels61: (string | null)[] = []
  labels88: (string | null)[] = []
  version = ''
  calib = $state<CalibUpdate | null>(null)
  /** dB level for the mic pill (updated ~25×/s) */
  level = $state(-90)
  /** input clipped during the last second */
  clip = $state(false)
  lastNote = $state<number | null>(null)
  recentKeys = $state<KeySent[]>([])
  toast = $state<{ text: string; kind: 'info' | 'error' | 'good' } | null>(null)
  /** Settings drawer (slides in from the left, under the title bar). */
  settingsOpen = $state(false)
  /** a song to open in «Обучение» (e.g. a dropped file); LearnView picks it up */
  pendingSong = $state<string | null>(null)
  settingsSection = $state<SettingsSection>('general')
  /** drawer stretched over the whole window (remembered) */
  settingsWide = $state(readFlag('mp.settingsWide'))
  /** MIDI song library panel in Learn tab (remembered; default open) */
  libOpen = $state(readFlagDefault('mp.libOpen', true))
  /** hotkey actions whose key could not be registered */
  hotkeyErrors = $state<HotkeyAction[]>([])
  /** true while Settings → Binds is recording a new shortcut */
  hotkeysSuspended = $state(false)
  private saveTimer: number | undefined
  private toastTimer: number | undefined

  async init() {
    try {
      const b = await api.bootstrap()
      this.config = b.config
      this.status = b.status
      this.devices = b.devices
      this.profiles = b.profiles
      this.labels61 = b.labels61
      this.labels88 = b.labels88
      this.version = b.version
      // "My instruments" moved from a tab into the settings drawer
      if ((this.config.tab as string) === 'instruments') this.config.tab = 'qwerty'
      // browser preview only: #settings=binds[,wide] opens the drawer (for screenshots)
      const m = !inTauri && location.hash.match(/settings=(\w+)(,wide)?/)
      if (!inTauri && location.hash.includes('favs')) this.config.favorites = ['demo:5', 'demo:2']
      if (!inTauri && location.hash.includes('song')) this.config.last_song = 'demo:1'
      if (!inTauri && location.hash.includes('labels')) this.config.learn.labels = 'qwerty'
      const vs = !inTauri && location.hash.match(/vis=(\w+)/)
      if (vs) this.config.visual.style = vs[1] as Config['visual']['style']
      const lm = !inTauri && location.hash.match(/mode=(\w+)/)
      if (lm) this.config.learn.mode = lm[1] as Config['learn']['mode']
      const tb = !inTauri && location.hash.match(/tab=(\w+)/)
      if (tb) this.config.tab = tb[1] as Config['tab']
      const lk = !inTauri && location.hash.match(/look=([\d.]+)/)
      if (lk) this.config.learn.lookahead = +lk[1]
      const fx = !inTauri && location.hash.match(/fx=([\d.]+)/)
      if (fx) this.config.visual.fx_glow = +fx[1]
      const kg = !inTauri && location.hash.match(/kg=([\d.]+)/)
      if (kg) this.config.visual.key_glow = +kg[1]
      const gw = !inTauri && location.hash.match(/gl=([\d.]+)/)
      if (gw) this.config.visual.glow = +gw[1]
      const sp = !inTauri && location.hash.match(/sp=(\d)/)
      if (sp) this.config.visual.sparks = +sp[1]
      const fl = !inTauri && location.hash.match(/len=([\d.]+)/)
      if (fl) this.config.visual.fx_len = +fl[1]
      if (!inTauri && location.hash.includes('favonly')) {
        try {
          localStorage.setItem('mp.favOnly', '1')
        } catch {
          /* preview only */
        }
      }
      if (m) {
        this.settingsSection = m[1] as SettingsSection
        this.settingsOpen = true
        this.settingsWide = !!m[2]
      }
      this.ready = true
    } catch (e) {
      this.error = String(e)
      return
    }
    on<NoteEvent>('note', (e) => {
      if (e.on) live.held.set(e.note, e)
      else live.held.delete(e.note)
      if (e.on) this.lastNote = e.note
      for (const l of live.listeners) l(e)
    })
    on<Meter>('meter', (m) => {
      live.meter = m
      this.level = m.db
      if (this.clip !== !!m.clip) this.clip = !!m.clip
    })
    on<Status>('status', (s) => (this.status = s))
    on<Config>('config', (c) => (this.config = c))
    on<CalibUpdate>('calib', (c) => (this.calib = c))
    on<HotkeyAction[]>('hotkey-errors', (a) => (this.hotkeyErrors = a))
    on<KeySent>('key-sent', (k) => {
      if (k.on) live.keys.set(k.note, k)
      else live.keys.delete(k.note)
      for (const l of live.keyListeners) l(k)
      if (k.on) this.recentKeys = [k, ...this.recentKeys].slice(0, 14)
    })
  }

  /** Change settings locally and push them to the backend (debounced). */
  update(fn: (c: Config) => void) {
    fn(this.config)
    clearTimeout(this.saveTimer)
    this.saveTimer = window.setTimeout(async () => {
      try {
        const snapshot = $state.snapshot(this.config) as Config
        await api.setConfig(snapshot)
      } catch (e) {
        this.notify(String(e), 'error')
      }
    }, 120)
  }

  async refreshDevices() {
    this.devices = await api.devices()
  }

  notify(text: string, kind: 'info' | 'error' | 'good' = 'info') {
    this.toast = { text, kind }
    clearTimeout(this.toastTimer)
    this.toastTimer = window.setTimeout(() => (this.toast = null), 3800)
  }

  labels(): (string | null)[] {
    return this.config.qwerty.layout === 'roblox88' ? this.labels88 : this.labels61
  }

  isFavorite(path: string | null | undefined): boolean {
    return !!path && (this.config.favorites ?? []).includes(path)
  }

  /** Star / unstar a song; the newest star goes to the top of "Favourites". */
  toggleFavorite(path: string) {
    this.update((c) => {
      const list = c.favorites ?? []
      const i = list.indexOf(path)
      if (i >= 0) list.splice(i, 1)
      else list.unshift(path)
      c.favorites = list
    })
  }

  /** Open the settings drawer on a section (or toggle it when no section is given). */
  openSettings(section?: SettingsSection) {
    if (!section) {
      this.settingsOpen = !this.settingsOpen
    } else {
      this.settingsSection = section
      this.settingsOpen = true
    }
    if (this.settingsOpen) this.refreshDevices()
  }

  setSettingsWide(v: boolean) {
    this.settingsWide = v
    writeFlag('mp.settingsWide', v)
  }

  setLibOpen(v: boolean) {
    this.libOpen = v
    writeFlag('mp.libOpen', v)
  }
}

function readFlag(key: string): boolean {
  return readFlagDefault(key, false)
}

function readFlagDefault(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key)
    return raw === null ? fallback : raw === '1'
  } catch {
    return fallback
  }
}

function writeFlag(key: string, v: boolean) {
  try {
    localStorage.setItem(key, v ? '1' : '0')
  } catch {
    /* storage unavailable: just not remembered */
  }
}

export const app = new AppState()

export function onNote(fn: NoteListener): () => void {
  live.listeners.add(fn)
  return () => live.listeners.delete(fn)
}

export function onKeySent(fn: (k: KeySent) => void): () => void {
  live.keyListeners.add(fn)
  return () => live.keyListeners.delete(fn)
}
