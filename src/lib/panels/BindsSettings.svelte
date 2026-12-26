<script lang="ts">
  import { onDestroy } from 'svelte'
  import { app } from '../state.svelte'
  import { api } from '../api'
  import { t, type Key } from '../i18n.svelte'
  import { HOTKEY_DEFAULTS, caps, fromEvent, hotkeyName, isModifier, label, problem } from '../hotkey'
  import type { HotkeyAction } from '../types'
  import Field from '../ui/Field.svelte'
  import Icon from '../ui/Icon.svelte'
  import Toggle from '../ui/Toggle.svelte'

  const groups = $derived<{ title: string; hint: string; items: { id: HotkeyAction; hint: string }[] }[]>([
    {
      title: t('binds.learn_group'),
      hint: t('binds.learn_hint'),
      items: [
        { id: 'learn_pause', hint: t('binds.hint.learn_pause') },
        { id: 'learn_slower', hint: t('binds.hint.learn_slower') },
        { id: 'learn_faster', hint: t('binds.hint.learn_faster') },
      ],
    },
    {
      title: t('binds.qwerty_group'),
      hint: t('binds.qwerty_hint'),
      items: [{ id: 'qwerty_pause', hint: t('binds.hint.qwerty_pause') }],
    },
  ])

  let capturing = $state<HotkeyAction | null>(null)
  let errors = $state<Partial<Record<HotkeyAction, string>>>({})

  function get(id: HotkeyAction): string {
    return id === 'qwerty_pause' ? app.config.qwerty.hotkey : app.config.hotkeys[id]
  }
  function set(id: HotkeyAction, v: string) {
    app.update((c) => {
      if (id === 'qwerty_pause') c.qwerty.hotkey = v
      else c.hotkeys[id] = v
    })
  }
  function allIds(): HotkeyAction[] {
    return groups.flatMap((g) => g.items.map((i) => i.id))
  }

  function onKey(e: KeyboardEvent) {
    if (!capturing) return
    e.preventDefault()
    e.stopPropagation()
    if (e.repeat || isModifier(e.code)) return
    const id = capturing
    if (e.code === 'Escape' && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      stop()
      return
    }
    const s = fromEvent(e)
    const bad = problem(s)
    if (bad) {
      errors = { ...errors, [id]: bad }
      return
    }
    const other = allIds().find((x) => x !== id && get(x) && get(x).toLowerCase() === s.toLowerCase())
    if (other) {
      errors = { ...errors, [id]: t('binds.err_taken', { other: hotkeyName(other) }) }
      return
    }
    errors = { ...errors, [id]: undefined }
    set(id, s)
    stop()
  }

  function start(id: HotkeyAction) {
    if (capturing === id) {
      stop()
      return
    }
    errors = { ...errors, [id]: undefined }
    if (!capturing) {
      app.hotkeysSuspended = true
      api.hotkeysSuspend(true)
      window.addEventListener('keydown', onKey, true)
      window.addEventListener('pointerdown', onOutside, true)
    }
    capturing = id
  }
  function stop(immediate = false) {
    if (!capturing) return
    capturing = null
    window.removeEventListener('keydown', onKey, true)
    window.removeEventListener('pointerdown', onOutside, true)
    if (immediate) {
      app.hotkeysSuspended = false
      api.hotkeysSuspend(false)
    } else {
      setTimeout(() => {
        app.hotkeysSuspended = false
        api.hotkeysSuspend(false)
      }, 250)
    }
  }
  function onOutside(e: PointerEvent) {
    if (!(e.target as HTMLElement).closest('.bind')) stop()
  }
  onDestroy(() => stop(true))

  function clear(id: HotkeyAction) {
    stop()
    errors = { ...errors, [id]: undefined }
    set(id, '')
  }
  function reset(id: HotkeyAction) {
    stop()
    const d = HOTKEY_DEFAULTS[id]
    const other = allIds().find((x) => x !== id && get(x).toLowerCase() === d.toLowerCase())
    if (other) {
      errors = { ...errors, [id]: t('binds.err_default_taken', { key: label(d), other: hotkeyName(other) }) }
      return
    }
    errors = { ...errors, [id]: undefined }
    set(id, d)
  }
</script>

<p class="intro">{t('binds.intro')}</p>

<div class="group">
  <div class="gl">{t('binds.behavior')}</div>
  <Field
    label={t('binds.pass')}
    hint={app.config.hotkeys.passthrough ? t('binds.pass_on') : t('binds.pass_off')}
    for="binds-pass"
  >
    <Toggle id="binds-pass" checked={app.config.hotkeys.passthrough ?? false} onchange={(v) => app.update((x) => (x.hotkeys.passthrough = v))} />
  </Field>
</div>

{#each groups as g (g.title)}
  <div class="group">
    <div class="gl">{g.title}</div>
    <p class="ghint">{g.hint}</p>
    {#each g.items as it (it.id)}
      {@const v = get(it.id)}
      {@const err = errors[it.id] ?? (app.hotkeyErrors.includes(it.id) && v ? t('binds.err_busy') : undefined)}
      <div class="row" class:has-err={!!err}>
        <div class="lab">
          <span class="name">{t(`binds.name.${it.id}` as Key)}</span>
          <span class="hint">{it.hint}</span>
        </div>
        <div class="ctl">
          <button
            type="button"
            class="bind"
            class:listening={capturing === it.id}
            class:empty={!v}
            aria-label="{hotkeyName(it.id)}: {label(v)}"
            onclick={() => start(it.id)}
          >
            {#if capturing === it.id}
              <span class="wait">{t('binds.wait_key')}</span>
            {:else if v}
              {#each caps(v) as c, i (i)}
                {#if i > 0}<span class="plus">+</span>{/if}<kbd>{c}</kbd>
              {/each}
            {:else}
              <span class="none">{t('common.not_bound')}</span>
            {/if}
          </button>
          <button type="button" class="ic" title={t('binds.clear')} aria-label={t('binds.clear')} disabled={!v} onclick={() => clear(it.id)}><Icon name="trash" size={15} /></button>
          <button
            type="button"
            class="ic"
            title={t('binds.reset', { key: label(HOTKEY_DEFAULTS[it.id]) })}
            aria-label={t('binds.reset_aria')}
            disabled={v === HOTKEY_DEFAULTS[it.id]}
            onclick={() => reset(it.id)}><Icon name="restart" size={15} /></button
          >
        </div>
        {#if err}<p class="err">{err}</p>{/if}
      </div>
    {/each}
  </div>
{/each}

<p class="foot">{t('binds.foot')}</p>

<style>
  .intro {
    margin: 0 0 14px;
    color: var(--muted);
    font-size: var(--fs-sm);
    line-height: 1.5;
    max-width: 64ch;
  }
  .group {
    padding: 4px 0 12px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 10px;
  }
  .gl {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 4px 0 2px;
  }
  .ghint {
    margin: 0 0 6px;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px 14px;
    padding: 9px 0;
  }
  .lab {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    font-size: var(--fs-sm);
    font-weight: 560;
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.35;
  }
  .ctl {
    display: flex;
    align-items: center;
    gap: 4px;
  }
  .bind {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
    min-width: 118px;
    height: 34px;
    padding: 0 10px;
    border-radius: 9px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--text);
    transition:
      border-color 0.15s var(--ease),
      background 0.15s var(--ease);
  }
  .bind:hover {
    border-color: var(--muted);
  }
  .bind.listening {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-2));
    animation: breathe 1.1s ease-in-out infinite alternate;
  }
  @keyframes breathe {
    to {
      box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 18%, transparent);
    }
  }
  kbd {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 650;
    padding: 3px 7px;
    border-radius: 6px;
    background: var(--surface);
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    line-height: 1;
  }
  .plus {
    color: var(--faint);
    font-size: var(--fs-xs);
  }
  .wait {
    font-size: var(--fs-sm);
    color: var(--accent);
    font-weight: 600;
  }
  .none {
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .ic {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 8px;
    border: 0;
    background: none;
    color: var(--faint);
  }
  .ic:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }
  .ic:disabled {
    opacity: 0.3;
  }
  .err {
    grid-column: 1 / -1;
    margin: 0;
    font-size: var(--fs-xs);
    color: var(--wrong);
    text-align: right;
  }
  .foot {
    font-size: var(--fs-xs);
    color: var(--faint);
    margin: 4px 0 0;
    line-height: 1.5;
  }
</style>
