// Hotkey strings shared with the backend:
// modifiers "Ctrl" "Alt" "Shift" "Super", then a KeyboardEvent.code ("F3", "KeyP", "Digit1").
import { t, type Key } from './i18n.svelte'
import type { Config, HotkeyAction } from './types'

export const HOTKEY_DEFAULTS: Record<HotkeyAction, string> = {
  qwerty_pause: 'F8',
  learn_pause: 'F3',
  learn_slower: 'F4',
  learn_faster: 'F5',
}

export function hotkeyName(id: HotkeyAction): string {
  return t(`binds.name.${id}` as Key)
}

const MODS = ['Ctrl', 'Alt', 'Shift', 'Super'] as const
const MOD_CODES = new Set(['ControlLeft', 'ControlRight', 'AltLeft', 'AltRight', 'ShiftLeft', 'ShiftRight', 'MetaLeft', 'MetaRight', 'OSLeft', 'OSRight'])

/** Keys the QWERTY layouts press in the game: binding them would make the app trigger itself. */
const GAME_KEYS = /^(Key[A-Z]|Digit\d|Space|Minus|Equal|BracketLeft|BracketRight|Semicolon|Quote|Comma|Period|Slash|Backslash|Backquote)$/

export function isModifier(code: string): boolean {
  return MOD_CODES.has(code)
}

/** Shortcut string for a key press, e.g. "Ctrl+Alt+KeyP". */
export function fromEvent(e: KeyboardEvent): string {
  const parts: string[] = []
  if (e.ctrlKey) parts.push('Ctrl')
  if (e.altKey) parts.push('Alt')
  if (e.shiftKey) parts.push('Shift')
  if (e.metaKey) parts.push('Super')
  parts.push(e.code)
  return parts.join('+')
}

/** Why this shortcut can't be used, or null if it's fine. */
export function problem(s: string): string | null {
  const parts = s.split('+')
  const key = parts[parts.length - 1]
  const strongMod = parts.some((p) => p === 'Ctrl' || p === 'Alt' || p === 'Super')
  if (!key || key === 'Unidentified') return t('binds.err_bad_key')
  if (!strongMod && GAME_KEYS.test(key)) return t('binds.err_game_key')
  return null
}

const KEY_LABELS: Record<string, string> = {
  Space: 'Space',
  ArrowUp: '↑',
  ArrowDown: '↓',
  ArrowLeft: '←',
  ArrowRight: '→',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  Insert: 'Ins',
  Delete: 'Del',
  Backquote: '`',
  Minus: '-',
  Equal: '=',
  BracketLeft: '[',
  BracketRight: ']',
  Semicolon: ';',
  Quote: "'",
  Comma: ',',
  Period: '.',
  Slash: '/',
  Backslash: '\\',
  NumpadAdd: 'Num +',
  NumpadSubtract: 'Num −',
  NumpadMultiply: 'Num *',
  NumpadDivide: 'Num /',
  NumpadDecimal: 'Num .',
  NumpadEnter: 'Num Enter',
  ScrollLock: 'Scroll',
}

function keyLabel(code: string): string {
  if (KEY_LABELS[code]) return KEY_LABELS[code]
  if (/^Key[A-Z]$/.test(code)) return code.slice(3)
  if (/^Digit\d$/.test(code)) return code.slice(5)
  if (/^Numpad\d$/.test(code)) return 'Num ' + code.slice(6)
  return code
}

/** Keycap labels for display: "Ctrl+Alt+KeyP" → ["Ctrl", "Alt", "P"]. */
export function caps(s: string): string[] {
  if (!s) return []
  return s.split('+').map((p) => ((MODS as readonly string[]).includes(p) ? (p === 'Super' ? 'Win' : p) : keyLabel(p)))
}

/** One-line label: "Ctrl + Alt + P". */
export function label(s: string): string {
  return caps(s).join(' + ') || t('common.not_bound')
}

interface ParsedBind {
  id: HotkeyAction
  code: string
  ctrl: boolean
  alt: boolean
  shift: boolean
  meta: boolean
}

function parseBind(id: HotkeyAction, s: string): ParsedBind | null {
  const trimmed = s.trim()
  if (!trimmed) return null
  let ctrl = false
  let alt = false
  let shift = false
  let meta = false
  let code = ''
  for (const raw of trimmed.split('+')) {
    const p = raw.trim()
    if (!p) return null
    const lo = p.toLowerCase()
    if (lo === 'ctrl' || lo === 'control') ctrl = true
    else if (lo === 'alt') alt = true
    else if (lo === 'shift') shift = true
    else if (lo === 'super' || lo === 'meta' || lo === 'win' || lo === 'cmd') meta = true
    else if (code) return null
    else code = p
  }
  if (!code) return null
  return { id, code: code.toLowerCase(), ctrl, alt, shift, meta }
}

/** Match a DOM KeyboardEvent against configured global hotkeys (same rules as Rust `hotkeys::match_bind`:
 *  Pass 1 exact modifiers; Pass 2 unmodified binds tolerate Shift/Ctrl, never Alt/Win). */
export function matchHotkeyEvent(e: KeyboardEvent, cfg: Config): HotkeyAction | null {
  if (isModifier(e.code)) return null
  const list: ParsedBind[] = []
  const pairs: [HotkeyAction, string][] = [
    ['qwerty_pause', cfg.qwerty.hotkey],
    ['learn_pause', cfg.hotkeys.learn_pause],
    ['learn_slower', cfg.hotkeys.learn_slower],
    ['learn_faster', cfg.hotkeys.learn_faster],
  ]
  for (const [id, s] of pairs) {
    const b = parseBind(id, s)
    if (b) list.push(b)
  }
  const code = e.code.toLowerCase()
  for (const b of list) {
    if (b.code === code && b.ctrl === e.ctrlKey && b.alt === e.altKey && b.shift === e.shiftKey && b.meta === e.metaKey) {
      return b.id
    }
  }
  if (!e.altKey && !e.metaKey) {
    for (const b of list) {
      if (b.code === code && !b.ctrl && !b.alt && !b.shift && !b.meta) {
        return b.id
      }
    }
  }
  return null
}
