export type Theme = 'night' | 'light' | 'oled'
export type Language = 'auto' | 'ru' | 'en'
export type Tab = 'learn' | 'qwerty' | 'midi'

export interface DetectorParams {
  sensitivity: number
  rel_threshold: number
  sparsity: number
  harmonic_reject: number
  confirm_frames: number
  echo_guard_ms: number
  note_lo: number
  note_hi: number
  max_poly: number
  a4: number
  restrike_share: number
  /** 0 = off, 1 = normal, 2 = strict */
  voice_filter: number
}

export interface LearnConfig {
  input: 'mic' | 'midi' | 'keyboard'
  mode: 'wait' | 'free' | 'listen'
  hands: 'both' | 'right' | 'left'
  speed: number
  labels: 'auto' | 'none' | 'notes' | 'qwerty'
  lookahead: number
  split_note: number
  play_other_hand: boolean
  metronome: boolean
  input_sound: boolean
  send_keys: boolean
  send_auto: boolean
  /** auto-play holds game keys for the note's length (long notes capped) */
  auto_sustain: boolean
}

export interface QwertyConfig {
  source: 'mic' | 'midi'
  layout: 'roblox61' | 'roblox88'
  /** Learning picks 61 or 88 from the song */
  layout_auto: boolean
  press: 'hold' | 'tap'
  tap_ms: number
  out_of_range: 'fold' | 'skip'
  transpose: number
  target_mode: 'list' | 'any'
  targets: string[]
  enabled: boolean
  hotkey: string
  /** notes from the instrument also sound on the built-in piano */
  local_sound: boolean
}

export interface MidiConfig {
  source: 'mic' | 'midi'
  out_port: string | null
  local_sound: boolean
  velocity: 'dynamic' | 'fixed'
  fixed_velocity: number
  transpose: number
  channel: number
}

/** Look of the note stage (Settings → «Вид»). */
export interface Visual {
  style: 'neon' | 'trail' | 'simple'
  /** glow of the notes, 0..1.5, 1 = as designed */
  glow: number
  /** glow of the pressed piano keys, 0..1.5 */
  key_glow: number
  /** haze, flashes and light above the keys, 0..1.5 */
  fx_glow: number
  /** how long note effects live and how high they float, 0.25..2 */
  fx_len: number
  /** 0 few, 1 normal, 2 many */
  sparks: number
  bg_dust: boolean
  /** «Шлейф»: falling notes shed sparkles */
  note_particles: boolean
}

export interface Config {
  language: Language
  theme: Theme
  accent: string
  tab: Tab
  audio_input: string | null
  input_channel: 'auto' | 'left' | 'right' | 'mix'
  audio_output: string | null
  midi_in_port: string | null
  detector: DetectorParams
  learn: LearnConfig
  qwerty: QwertyConfig
  midi: MidiConfig
  library_dirs: string[]
  volume: number
  /** built-in piano: notes ring on after the key is let go */
  sustain: boolean
  /** 0..1 how long they ring */
  sustain_amount: number
  monitor: boolean
  monitor_volume: number
  /** second output for friends (virtual cable → Discord mic); null = off */
  friends_output: string | null
  friends_volume: number
  /** mix my own voice mic into it */
  friends_mic: boolean
  friends_mic_input: string | null
  friends_mic_volume: number
  always_on_top: boolean
  sfx: boolean
  /** master switch of the built-in piano */
  piano_sound: boolean
  /** mic muted: heard sound doesn't become notes */
  mic_muted: boolean
  sfx_volume: number
  active_profile: string
  last_song: string | null
  hotkeys: Hotkeys
  /** favourite songs (paths), most recently starred first */
  favorites: string[]
  /** MIDI folders where dropped files go in without asking */
  trusted_dirs: string[]
  visual: Visual
}

/** Global hotkeys, shortcut strings ("F3", "Ctrl+Alt+KeyP"); '' = not bound. */
export interface Hotkeys {
  learn_pause: string
  learn_slower: string
  learn_faster: string
  /** When true, bound keys also pass through to the active game/window. */
  passthrough: boolean
}

export type HotkeyAction = 'qwerty_pause' | 'learn_pause' | 'learn_slower' | 'learn_faster'

export type SettingsSection = 'general' | 'look' | 'mic' | 'instruments' | 'binds' | 'storage'

export interface StorageInfo {
  data_dir: string
  settings_bytes: number
  presets: number
  presets_bytes: number
  recordings: number
  recordings_bytes: number
  webview_dir: string
  webview_bytes: number
  library: { dir: string; exists: boolean; files: number; bytes: number }[]
}

export interface Devices {
  audio_inputs: string[]
  audio_outputs: string[]
  default_input: string | null
  midi_inputs: string[]
  midi_outputs: string[]
}

export interface Status {
  mic: string | null
  mic_sr: number
  mic_error: string | null
  out: string | null
  out_error: string | null
  friends_out: string | null
  friends_error: string | null
  friends_mic: string | null
  samples_ready: boolean
  templates_ready: boolean
  profile_name: string
  qwerty_enabled: boolean
  target_ok: boolean
  fg_exe: string
  midi_out: string | null
  midi_out_error: string | null
  midi_in: string | null
  midi_in_error: string | null
  calibrating: boolean
  cpu: number
}

export interface Profile {
  id: string
  name: string
  created: number
  mic: string
  lo: number
  hi: number
  recorded: number
  quick: boolean
  a4: number
}

export interface Bootstrap {
  config: Config
  devices: Devices
  profiles: Profile[]
  status: Status
  labels61: (string | null)[]
  labels88: (string | null)[]
  version: string
}

export interface NoteEvent {
  on: boolean
  note: number
  vel: number
  src: 'mic' | 'midi' | 'ui' | 'key'
  t: number
}

export interface Meter {
  db: number
  act: number[]
  onset: boolean
  clip: boolean
}

export interface KeySent {
  note: number
  key_note: number
  label: string
  on: boolean
}

export interface SongNote {
  n: number
  s: number
  d: number
  v: number
  tr: number
  ch: number
  hand: number
}

export interface Song {
  name: string
  path: string
  duration: number
  bpm: number
  beats: number[]
  bars: number[]
  tracks: { index: number; name: string; notes: number; mean_pitch: number; hand: number }[]
  notes: SongNote[]
  pedal: [number, boolean][]
}

export interface LibEntry {
  name: string
  path: string
  folder: string
  duration: number
  notes: number
  nps: number
  span: number
  ok: boolean
}

export interface CalibSpec {
  name: string
  lo: number
  hi: number
  step: number
  lang?: 'ru' | 'en'
}

export type CalibAction = 'retry' | 'accept' | 'skip' | 'back' | 'cancel' | 'finish'

export interface CalibUpdate {
  state: 'noise' | 'waiting' | 'capturing' | 'review' | 'done' | 'cancelled'
  key: number | null
  key_name: string
  index: number
  total: number
  recorded: number[]
  progress: number
  level_db: number
  message: string
  heard: number | null
  noise_db: number
  clip: boolean
}
