// Backend bridge. Inside Tauri it calls Rust commands; in a plain browser (UI preview)
// it falls back to a small simulation so every screen can be exercised.
import type { Bootstrap, CalibAction, CalibSpec, CalibUpdate, Config, Devices, KeySent, LibEntry, Meter, NoteEvent, Profile, Song, Status, StorageInfo } from './types'

export const inTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

type Handler<T> = (payload: T) => void

let tauriCore: typeof import('@tauri-apps/api/core') | null = null
let tauriEvent: typeof import('@tauri-apps/api/event') | null = null

async function core() {
  if (!tauriCore) tauriCore = await import('@tauri-apps/api/core')
  return tauriCore
}
async function events() {
  if (!tauriEvent) tauriEvent = await import('@tauri-apps/api/event')
  return tauriEvent
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (inTauri) {
    const c = await core()
    return c.invoke<T>(cmd, args)
  }
  return mock.invoke(cmd, args) as Promise<T>
}

export async function on<T>(name: string, handler: Handler<T>): Promise<() => void> {
  if (inTauri) {
    const e = await events()
    return e.listen<T>(name, (ev) => handler(ev.payload))
  }
  return mock.listen(name, handler as Handler<unknown>)
}

export const api = {
  bootstrap: () => call<Bootstrap>('bootstrap'),
  devices: () => call<Devices>('devices'),
  setConfig: (config: Config) => call<Config>('set_config', { config }),
  scanLibrary: () => call<LibEntry[]>('scan_library'),
  loadSong: (path: string) => call<Song>('load_song', { path }),
  importMidi: (path: string) => call<string>('import_midi', { path }),
  uiNote: (on: boolean, note: number, vel = 90) => call<void>('ui_note', { on, note, vel }),
  synthNote: (on: boolean, note: number, vel = 80) => call<void>('synth_note', { on, note, vel }),
  /** A note the lesson plays by itself (may go to the game, see `learn.send_auto`). */
  autoNote: (on: boolean, note: number, vel = 80) => call<void>('auto_note', { on, note, vel }),
  autoAllOff: () => call<void>('auto_all_off'),
  synthAllOff: () => call<void>('synth_all_off'),
  synthSustain: (on: boolean) => call<void>('synth_sustain', { on }),
  click: (hz: number, gain: number) => call<void>('synth_click', { hz, gain }),
  toggleQwerty: () => call<boolean>('toggle_qwerty'),
  calibStart: (spec: CalibSpec) => call<void>('calib_start', { spec }),
  calibAction: (action: CalibAction) => call<void>('calib_action', { action }),
  calibSave: (name: string) => call<Profile>('calib_save', { name }),
  profiles: () => call<Profile[]>('profiles_list'),
  profileRename: (id: string, name: string) => call<Profile[]>('profile_rename', { id, name }),
  profileDelete: (id: string) => call<Profile[]>('profile_delete', { id }),
  status: () => call<Status>('status'),
  /** Release global hotkeys while a new key is being recorded. */
  hotkeysSuspend: (on: boolean) => call<void>('hotkeys_suspend', { on }),
  /** Trigger a configured hotkey when Micro-Piano itself has keyboard focus. */
  triggerHotkey: (id: string) => call<void>('trigger_hotkey', { id }),
  storageInfo: () => call<StorageInfo>('storage_info'),
  storageDeleteRecordings: () => call<StorageInfo>('storage_delete_recordings'),
  openFolder: (which: 'data' | 'webview' | 'library', path?: string) => call<void>('open_folder', { which, path }),
  openUrl: (url: string) => call<void>('open_url', { url }),
}

export async function pickFolder(title = 'MIDI folder'): Promise<string | null> {
  if (!inTauri) return 'C:\\Users\\demo\\Music\\midi'
  const d = await import('@tauri-apps/plugin-dialog')
  const r = await d.open({ directory: true, multiple: false, title })
  return typeof r === 'string' ? r : null
}

export async function pickMidiFile(title = 'MIDI file'): Promise<string | null> {
  if (!inTauri) return null
  const d = await import('@tauri-apps/plugin-dialog')
  const r = await d.open({ multiple: false, title, filters: [{ name: 'MIDI', extensions: ['mid', 'midi'] }] })
  return typeof r === 'string' ? r : null
}

export async function windowAction(a: 'min' | 'max' | 'close' | 'drag') {
  if (!inTauri) return
  const { getCurrentWindow } = await import('@tauri-apps/api/window')
  const w = getCurrentWindow()
  if (a === 'min') await w.minimize()
  else if (a === 'max') await w.toggleMaximize()
  else if (a === 'close') await w.close()
  else await w.startDragging()
}

// ------------------------------------------------------------------ browser simulation

const mock = (() => {
  const listeners = new Map<string, Set<Handler<unknown>>>()
  const emit = (name: string, payload: unknown) => listeners.get(name)?.forEach((h) => h(payload))
  const t0 = performance.now()
  const now = () => (performance.now() - t0) / 1000
  const held = new Set<number>()

  const config: Config = {
    language: 'auto',
    theme: 'night',
    accent: 'aurora',
    tab: 'learn',
    audio_input: null,
    input_channel: 'auto',
    audio_output: null,
    midi_in_port: null,
    detector: { sensitivity: 0.55, rel_threshold: 0.2, sparsity: 0.35, harmonic_reject: 0.4, confirm_frames: 3, echo_guard_ms: 100, note_lo: 21, note_hi: 108, max_poly: 12, a4: 440, restrike_share: 0.4, voice_filter: 1 },
    learn: { input: 'keyboard', mode: 'wait', hands: 'both', speed: 1, labels: 'auto', lookahead: 3, split_note: 60, play_other_hand: true, metronome: false, input_sound: true, send_keys: false, send_auto: false, auto_sustain: true },
    qwerty: { source: 'mic', layout: 'roblox88', layout_auto: true, press: 'hold', tap_ms: 35, out_of_range: 'fold', transpose: 0, target_mode: 'any', targets: [], enabled: true, hotkey: 'F8', local_sound: false },
    midi: { source: 'mic', out_port: 'loopMIDI Port', local_sound: false, velocity: 'dynamic', fixed_velocity: 96, transpose: 0, channel: 0 },
    library_dirs: ['C:\\Users\\demo\\Music\\midi'],
    volume: 0.8,
    sustain: false,
    sustain_amount: 0.5,
    monitor: false,
    monitor_volume: 0.8,
    friends_output: null,
    friends_volume: 1,
    friends_mic: true,
    friends_mic_input: null,
    friends_mic_volume: 1,
    always_on_top: false,
    sfx: true,
    piano_sound: true,
    mic_muted: false,
    sfx_volume: 0.5,
    active_profile: 'default',
    last_song: null,
    hotkeys: { learn_pause: 'F3', learn_slower: 'F4', learn_faster: 'F5', passthrough: false },
    favorites: [],
    trusted_dirs: [],
    visual: { style: 'neon', glow: 1, key_glow: 1, fx_glow: 1, fx_len: 1, sparks: 1, bg_dust: true, note_particles: true },
  }
  const layout61 = '1!2@34$5%6^78*9(0qQwWeErtTyYuiIoOpPasSdDfgGhHjJklLzZxcCvVbBnm'
  const labels61: (string | null)[] = Array.from({ length: 128 }, (_, n) => (n >= 36 && n <= 96 ? layout61[n - 36] : null))
  const labels88 = labels61.map((l, n) => l ?? (n >= 21 && n <= 35 ? 'Ctrl+' + '1234567890qwert'[n - 21] : n >= 97 && n <= 108 ? 'Ctrl+' + 'yuiopasdfghj'[n - 97] : null))
  let profiles: Profile[] = [
    { id: 'demo1', name: 'Мой синтезатор (пример)', created: Date.now() / 1000 - 86400 * 3, mic: 'Микрофон (Realtek Audio)', lo: 36, hi: 96, recorded: 61, quick: false, a4: 440 },
  ]
  const status: Status = {
    mic: 'Микрофон (демо)',
    mic_sr: 48000,
    mic_error: null,
    out: 'Динамики (демо)',
    out_error: null,
    friends_out: null,
    friends_error: null,
    friends_mic: null,
    samples_ready: true,
    templates_ready: true,
    profile_name: 'Рояль (по умолчанию)',
    qwerty_enabled: true,
    target_ok: false,
    fg_exe: 'MicroPiano.exe',
    midi_out: 'loopMIDI Port',
    midi_out_error: null,
    midi_in: null,
    midi_in_error: null,
    calibrating: false,
    cpu: 0.07,
  }

  // meter animation
  setInterval(() => {
    const act = Array.from({ length: 88 }, (_, i) => (held.has(i + 21) ? 180 + Math.random() * 60 : Math.random() < 0.02 ? Math.random() * 40 : 0))
    const db = held.size ? -22 - Math.random() * 6 : -62 - Math.random() * 4
    emit('meter', { db, act, onset: false, clip: false } satisfies Meter)
  }, 40)
  setInterval(() => emit('status', { ...status }), 600)

  // calibration simulation
  let calib: CalibUpdate | null = null
  let calibTimer: number | undefined
  const calibKeys: number[] = []
  function calibEmit() {
    if (calib) emit('calib', { ...calib })
  }

  function demoSong(): Song {
    const notes: Song['notes'] = []
    const bpm = 96
    const beat = 60 / bpm
    const prog = [
      [57, 60, 64],
      [53, 57, 60],
      [48, 52, 55],
      [55, 59, 62],
    ]
    const melody = [76, 74, 72, 74, 76, 76, 76, 74, 74, 74, 76, 79, 79, 76, 74, 72, 74, 76, 76, 76, 76, 74, 74, 76, 74, 72]
    let t = 1
    for (let bar = 0; bar < 8; bar++) {
      const ch = prog[bar % 4]
      notes.push({ n: ch[0] - 24, s: t, d: beat * 3.8, v: 80, tr: 1, ch: 1, hand: 1 })
      for (let k = 0; k < 4; k++) for (const n of ch) notes.push({ n: n - 12, s: t + k * beat, d: beat * 0.9, v: 70, tr: 1, ch: 1, hand: 1 })
      for (let k = 0; k < 4; k++) {
        const m = melody[(bar * 4 + k) % melody.length]
        notes.push({ n: m, s: t + k * beat, d: beat * (k === 3 ? 0.9 : 0.95), v: 90, tr: 0, ch: 0, hand: 0 })
      }
      t += beat * 4
    }
    const bars = Array.from({ length: 9 }, (_, i) => 1 + i * beat * 4)
    const beats = Array.from({ length: 32 }, (_, i) => 1 + i * beat).filter((_, i) => i % 4 !== 0)
    return { name: 'Демо: Мелодия в ля миноре', path: 'demo', duration: t + 1, bpm, beats, bars, tracks: [], notes: notes.sort((a, b) => a.s - b.s), pedal: [] }
  }

  async function invoke(cmd: string, args: Record<string, unknown> = {}): Promise<unknown> {
    switch (cmd) {
      case 'bootstrap':
        return { config: structuredClone(config), devices: (await invoke('devices')) as Devices, profiles, status, labels61, labels88, version: '0.1.0-preview' } satisfies Bootstrap
      case 'devices':
        return { audio_inputs: ['Микрофон (Realtek Audio)', 'Микрофон гарнитуры (USB)'], audio_outputs: ['Динамики (Realtek Audio)', 'Наушники (USB)'], default_input: 'Микрофон (Realtek Audio)', midi_inputs: [], midi_outputs: ['loopMIDI Port', 'Microsoft GS Wavetable Synth'] } satisfies Devices
      case 'set_config':
        Object.assign(config, args.config as Config)
        status.qwerty_enabled = config.qwerty.enabled
        return structuredClone(config)
      case 'scan_library':
        return [
          { name: 'Bach - Prelude in C Major', path: 'demo:1', folder: '__demo__', duration: 112, notes: 547, nps: 4.9, span: 45, ok: true },
          { name: 'Beethoven - Fur Elise', path: 'demo:2', folder: '__demo__', duration: 54, notes: 245, nps: 4.5, span: 48, ok: true },
        ] satisfies LibEntry[]
      case 'load_song':
        return { ...demoSong(), path: String(args.path ?? 'demo') }
      case 'hotkeys_suspend':
        return
      case 'open_url':
        if (typeof args.url === 'string') window.open(args.url, '_blank', 'noopener')
        return
      case 'trigger_hotkey': {
        const id = String(args.id ?? '')
        if (id === 'qwerty_pause') {
          if (config.tab === 'learn') {
            config.learn.send_keys = !config.learn.send_keys
            emit('config', structuredClone(config))
          } else {
            await invoke('toggle_qwerty')
          }
        } else if (id) {
          emit('hotkey', id)
        }
        return
      }
      case 'storage_info':
      case 'storage_delete_recordings': {
        const rec = cmd === 'storage_delete_recordings' ? 0 : 1
        return {
          data_dir: 'C:\\Users\\you\\AppData\\Roaming\\com.microqwerty.app',
          settings_bytes: 6_200,
          presets: 3,
          presets_bytes: 7_936_614,
          recordings: rec,
          recordings_bytes: rec * 7_300_000,
          webview_dir: 'C:\\Users\\you\\AppData\\Local\\com.microqwerty.app\\EBWebView',
          webview_bytes: 41_500_000,
          library: config.library_dirs.map((d, i) => ({ dir: d, exists: true, files: 150 - i * 40, bytes: 3_400_000 - i * 900_000 })),
        } satisfies StorageInfo
      }
      case 'open_folder':
        return
      case 'ui_note': {
        const { on, note, vel } = args as { on: boolean; note: number; vel: number }
        if (on) held.add(note)
        else held.delete(note)
        emit('note', { on, note, vel, src: 'ui', t: now() } satisfies NoteEvent)
        if (config.tab === 'qwerty' && labels61[note]) emit('key-sent', { note, key_note: note, label: labels61[note]!, on } satisfies KeySent)
        return
      }
      case 'toggle_qwerty':
        config.qwerty.enabled = !config.qwerty.enabled
        status.qwerty_enabled = config.qwerty.enabled
        emit('config', structuredClone(config))
        return config.qwerty.enabled
      case 'calib_start': {
        const spec = args.spec as CalibSpec
        calibKeys.length = 0
        for (let k = spec.lo; k <= spec.hi; k += spec.step) calibKeys.push(k)
        calib = { state: 'noise', key: calibKeys[0], key_name: '', index: 0, total: calibKeys.length, recorded: [], progress: 0, level_db: -60, message: 'Тишина: запоминаю шум комнаты…', heard: null, noise_db: -100, clip: false }
        status.calibrating = true
        let p = 0
        clearInterval(calibTimer)
        calibTimer = window.setInterval(() => {
          if (!calib) return
          if (calib.state === 'noise') {
            p += 0.05
            calib.progress = p
            if (p >= 1) {
              calib.state = 'waiting'
              calib.progress = 0
              calib.message = `Нажми и держи клавишу (~1 сек)`
            }
            calibEmit()
          } else if (calib.state === 'capturing') {
            calib.progress += 0.08
            if (calib.progress >= 1) {
              calib.recorded.push(calibKeys[calib.index])
              calib.index++
              calib.progress = 0
              if (calib.index >= calibKeys.length) {
                calib.state = 'done'
                calib.message = 'Готово! Сохрани пресет.'
              } else {
                calib.state = 'waiting'
                calib.key = calibKeys[calib.index]
                calib.message = 'Нажми и держи клавишу (~1 сек)'
              }
            }
            calibEmit()
          } else if (calib.state === 'waiting' && held.size) {
            calib.state = 'capturing'
            calib.message = 'Держи…'
            calibEmit()
          }
        }, 60)
        return
      }
      case 'calib_action': {
        const a = args.action as CalibAction
        if (!calib) return
        if (a === 'cancel') {
          calib.state = 'cancelled'
          status.calibrating = false
          clearInterval(calibTimer)
        } else if (a === 'skip' && calib.index < calibKeys.length) {
          calib.index++
          calib.key = calibKeys[calib.index] ?? null
          if (calib.index >= calibKeys.length) calib.state = 'done'
        } else if (a === 'finish') calib.state = 'done'
        calibEmit()
        return
      }
      case 'calib_save': {
        const p: Profile = { id: 'p' + Date.now(), name: (args.name as string) || 'Мой инструмент', created: Date.now() / 1000, mic: status.mic ?? '', lo: calibKeys[0] ?? 36, hi: calibKeys[calibKeys.length - 1] ?? 96, recorded: calib?.recorded.length ?? 0, quick: false, a4: 440 }
        profiles = [...profiles, p]
        config.active_profile = p.id
        status.calibrating = false
        clearInterval(calibTimer)
        emit('config', structuredClone(config))
        return p
      }
      case 'profiles_list':
        return profiles
      case 'profile_rename':
        profiles = profiles.map((p) => (p.id === args.id ? { ...p, name: args.name as string } : p))
        return profiles
      case 'profile_delete':
        profiles = profiles.filter((p) => p.id !== args.id)
        return profiles
      case 'status':
        return status
      default:
        return undefined
    }
  }

  function listen(name: string, h: Handler<unknown>) {
    if (!listeners.has(name)) listeners.set(name, new Set())
    listeners.get(name)!.add(h)
    return Promise.resolve(() => listeners.get(name)?.delete(h))
  }

  return { invoke, listen }
})()
