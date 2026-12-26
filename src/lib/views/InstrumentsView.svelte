<script lang="ts">
  import { app, live } from '../state.svelte'
  import { api } from '../api'
  import { currentLang, formatDate, t } from '../i18n.svelte'
  import { noteName } from '../render/keyboard'
  import type { Frame, KeyLight } from '../render/stage'
  import type { Profile } from '../types'
  import StageCanvas from '../StageCanvas.svelte'
  import Icon from '../ui/Icon.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Select from '../ui/Select.svelte'
  import Toggle from '../ui/Toggle.svelte'

  /** Shown inside the settings drawer (the drawer header carries the title). */
  let { embedded = false }: { embedded?: boolean } = $props()

  type Size = '61' | '49' | '76' | '88' | 'custom'
  const sizes = $derived<Record<Exclude<Size, 'custom'>, [number, number, string]>>({
    '49': [36, 84, t('inst.size49')],
    '61': [36, 96, t('inst.size61')],
    '76': [28, 103, t('inst.size76')],
    '88': [21, 108, t('inst.size88')],
  })
  let name = $state(t('inst.default_name'))
  let size = $state<Size>('61')
  let lo = $state(36)
  let hi = $state(96)
  let quick = $state(false)
  let saving = $state(false)
  let renaming = $state<string | null>(null)
  let renameText = $state('')
  let confirmDelete = $state<string | null>(null)

  const noteOpts = Array.from({ length: 88 }, (_, i) => 21 + i).map((n) => ({ value: String(n), label: noteName(n) }))
  const range = $derived<[number, number]>(size === 'custom' ? [Math.min(lo, hi), Math.max(lo, hi)] : [sizes[size][0], sizes[size][1]])
  const keyCount = $derived(range[1] - range[0] + 1)
  const toRecord = $derived(quick ? Math.ceil(keyCount / 3) + 1 : keyCount)
  const calib = $derived(app.calib && app.calib.state !== 'cancelled' ? app.calib : null)
  const running = $derived(!!calib && calib.state !== 'done')

  async function start() {
    try {
      await api.calibStart({ name, lo: range[0], hi: range[1], step: quick ? 3 : 1, lang: currentLang() })
    } catch (e) {
      app.notify(String(e), 'error')
    }
  }
  async function save() {
    saving = true
    try {
      const p = await api.calibSave(name)
      app.profiles = await api.profiles()
      app.calib = null
      app.notify(t('inst.saved_toast', { name: p.name }), 'good')
    } catch (e) {
      app.notify(String(e), 'error')
    } finally {
      saving = false
    }
  }
  function setMonitor(v: boolean) {
    app.update((c) => (c.monitor = v))
  }
  function cancel() {
    api.calibAction('cancel')
    app.calib = null
  }
  function select(id: string) {
    app.update((c) => (c.active_profile = id))
  }
  async function doRename(p: Profile) {
    app.profiles = await api.profileRename(p.id, renameText || p.name)
    renaming = null
  }
  async function doDelete(id: string) {
    app.profiles = await api.profileDelete(id)
    confirmDelete = null
  }

  // ---- stage for the wizard
  const keys = new Map<number, KeyLight>()
  let pulse = 0
  function frame(dt: number): Frame {
    pulse += dt
    keys.clear()
    const act = live.meter.act
    for (let i = 0; i < act.length; i++) if (act[i] > 60) keys.set(21 + i, { tint: 'accent', amount: Math.min(0.5, act[i] / 400) })
    if (calib) {
      for (const k of calib.recorded) keys.set(k, { tint: 'good', amount: 0.6 })
      if (calib.key !== null && calib.state !== 'done') {
        const capturing = calib.state === 'capturing'
        keys.set(calib.key, { tint: capturing ? 'rh' : 'hint', amount: capturing ? 1 : 0.55 + 0.45 * Math.sin(pulse * 6) })
      }
    }
    return { time: 0, lookahead: 3, mode: 'rise', notes: [], keys }
  }
  // -90..-10 dBFS: line inputs from a synth at low volume sit far below a microphone
  const toMeter = (db: number) => Math.max(0, Math.min(1, (db + 90) / 80))
  const lvl = $derived(toMeter(calib?.level_db ?? app.level))
  const noiseMark = $derived(calib && calib.noise_db > -100 ? toMeter(calib.noise_db) : null)
  const clipping = $derived(!!calib?.clip || app.clip)
</script>

<div class="inst" class:embedded>
  <aside class="list">
    {#if !embedded}<h2>{t('inst.title')}</h2>{/if}
    <p class="lead">{t('inst.lead')}</p>

    <button type="button" class="preset" class:active={app.config.active_profile === 'default'} onclick={() => select('default')}>
      <span class="pi builtin"><Icon name="piano" size={18} /></span>
      <span class="pt">
        <span class="pn">{t('profile.default')}</span>
        <span class="pm">{t('inst.default_desc')}</span>
      </span>
      {#if app.config.active_profile === 'default'}<span class="on">{t('inst.active')}</span>{/if}
    </button>

    {#each app.profiles as p (p.id)}
      <div class="preset" class:active={app.config.active_profile === p.id}>
        <button type="button" class="pmain" onclick={() => select(p.id)}>
          <span class="pi"><Icon name="wave" size={18} /></span>
          <span class="pt">
            {#if renaming === p.id}
              <!-- svelte-ignore a11y_autofocus -->
              <input
                class="rn"
                id="rename-{p.id}"
                bind:value={renameText}
                autofocus
                onclick={(e) => e.stopPropagation()}
                onkeydown={(e) => {
                  if (e.key === 'Enter') doRename(p)
                  if (e.key === 'Escape') renaming = null
                }}
              />
            {:else}
              <span class="pn">{p.name}</span>
            {/if}
            <span class="pm mono">{noteName(p.lo)}–{noteName(p.hi)} · {p.recorded} {t('inst.keys_short')}{p.quick ? ` · ${t('inst.quick_tag')}` : ''} · {formatDate(p.created)}</span>
            <span class="pm">{p.mic}</span>
          </span>
        </button>
        <div class="pact">
          {#if app.config.active_profile === p.id}<span class="on">{t('inst.active')}</span>{/if}
          {#if confirmDelete === p.id}
            <button type="button" class="danger" onclick={() => doDelete(p.id)}>{t('common.delete')}</button>
            <button type="button" class="ghost" onclick={() => (confirmDelete = null)}>{t('common.cancel')}</button>
          {:else}
            <button
              type="button"
              class="ic"
              aria-label={t('common.rename')}
              title={t('common.rename')}
              onclick={() => {
                renaming = p.id
                renameText = p.name
              }}><Icon name="edit" size={15} /></button
            >
            <button type="button" class="ic" aria-label={t('common.delete')} title={t('common.delete')} onclick={() => (confirmDelete = p.id)}><Icon name="trash" size={15} /></button>
          {/if}
        </div>
      </div>
    {/each}
  </aside>

  <section class="wizard">
    {#if !calib}
      <div class="setup">
        <div class="eyebrow">{t('inst.new_eyebrow')}</div>
        <h1>{t('inst.new_h1')}</h1>
        <ol class="steps">
          <li><b>{t('inst.step1_b')}</b> {t('inst.step1_t')}</li>
          <li><b>{t('inst.step2_b')}</b> {t('inst.step2_t')}</li>
          <li><b>{t('inst.step3_b')}</b> {t('inst.step3_t')}</li>
        </ol>
        <div class="form">
          <label for="cal-name">{t('inst.name')}</label>
          <input id="cal-name" bind:value={name} maxlength="60" />
          <span class="flab">{t('inst.size')}</span>
          <Segmented
            size="sm"
            value={size}
            onchange={(v) => (size = v)}
            options={[
              { value: '49', label: '49' },
              { value: '61', label: '61' },
              { value: '76', label: '76' },
              { value: '88', label: '88' },
              { value: 'custom', label: t('inst.custom') },
            ]}
          />
          {#if size === 'custom'}
            <span class="flab">{t('inst.range')}</span>
            <div class="rr">
              <Select id="cal-lo" value={String(lo)} options={noteOpts} onchange={(v) => (lo = Number(v ?? 36))} />
              <span>–</span>
              <Select id="cal-hi" value={String(hi)} options={noteOpts} onchange={(v) => (hi = Number(v ?? 96))} />
            </div>
          {:else}
            <span></span><span class="note mono">{sizes[size][2]}</span>
          {/if}
          <span class="flab">{t('inst.mode')}</span>
          <Segmented
            size="sm"
            value={quick ? 'quick' : 'full'}
            onchange={(v) => (quick = v === 'quick')}
            options={[
              { value: 'full', label: t('inst.full') },
              { value: 'quick', label: t('inst.quick') },
            ]}
          />
        </div>
        <div class="go">
          <button type="button" class="start" onclick={start} disabled={!app.status?.mic}><Icon name="record" size={14} /> {t('inst.start')}</button>
          <span class="est">{t('inst.est', { n: toRecord, min: Math.max(1, Math.round((toRecord * 2.4) / 60)) })}</span>
        </div>
        <div class="mon">
          <Toggle id="cal-mon" checked={app.config.monitor} onchange={setMonitor} />
          <label for="cal-mon">{t('inst.hear')} <span>{t('inst.hear_sub')}</span></label>
        </div>
        <p class="tips">{t('inst.tips')}</p>
      </div>
    {:else}
      <div class="run">
        <div class="readout">
          <div class="ring" style="--p:{calib.state === 'noise' || calib.state === 'capturing' ? calib.progress : 0}">
            <span class="big">{calib.state === 'noise' ? t('inst.quiet_ring') : calib.state === 'done' ? '✓' : calib.key_name || '—'}</span>
          </div>
          <div class="rtext">
            <div class="eyebrow">{calib.state === 'done' ? t('inst.done_eyebrow') : t('inst.key_progress', { cur: Math.min(calib.index + 1, calib.total), total: calib.total })}</div>
            <p class="msg" class:review={calib.state === 'review'}>{calib.message}</p>
            <div class="meter" class:clip={clipping} aria-label={t('inst.level_aria')}>
              <i style="width:{lvl * 100}%"></i>
              {#if noiseMark !== null}<b class="nmark" style="left:{noiseMark * 100}%" title={t('inst.noise_title')}></b>{/if}
            </div>
            <div class="lvltext mono">
              {#if clipping}
                <span class="clipmsg">{t('inst.clip_msg')}</span>
              {:else}
                {t('inst.signal', { db: Math.round(calib.level_db) })}{#if calib.noise_db > -100}&nbsp;· {t('inst.bg_noise', { db: Math.round(calib.noise_db) })}{/if}
              {/if}
            </div>
            <div class="prog">
              <i style="width:{(calib.recorded.length / Math.max(1, calib.total)) * 100}%"></i>
            </div>
          </div>
        </div>
        <div class="actions">
          {#if calib.state === 'review'}
            <button type="button" class="primary" onclick={() => api.calibAction('retry')}><Icon name="restart" size={15} /> {t('inst.retry')}</button>
            <button type="button" onclick={() => api.calibAction('accept')}><Icon name="check" size={15} /> {t('inst.accept')}</button>
          {:else if calib.state === 'done'}
            <input id="cal-save-name" class="savename" bind:value={name} maxlength="60" aria-label={t('inst.save_name_aria')} />
            <button type="button" class="primary" onclick={save} disabled={saving}><Icon name="check" size={15} /> {t('inst.save_btn')}</button>
          {/if}
          {#if running}
            <button type="button" onclick={() => api.calibAction('back')} disabled={calib.index === 0 || calib.state === 'noise'}><Icon name="back" size={15} /> {t('inst.back')}</button>
            <button type="button" onclick={() => api.calibAction('skip')} disabled={calib.state === 'noise'}><Icon name="skip" size={14} /> {t('inst.skip')}</button>
            <button type="button" onclick={() => api.calibAction('finish')} disabled={calib.recorded.length === 0}>{t('inst.finish_now')}</button>
          {/if}
          <button type="button" class="ghost" onclick={cancel}>{t('common.cancel')}</button>
          <div class="mon run-mon">
            <Toggle id="cal-mon-run" checked={app.config.monitor} onchange={setMonitor} />
            <label for="cal-mon-run">{t('inst.hear')}</label>
          </div>
        </div>
        <div class="kb">
          <StageCanvas {frame} lo={Math.max(21, range[0])} hi={Math.min(108, range[1])} />
        </div>
      </div>
    {/if}
  </section>
</div>

<style>
  .inst {
    display: grid;
    grid-template-columns: 360px 1fr;
    height: 100%;
    min-height: 0;
  }
  .list {
    border-right: 1px solid var(--line);
    padding: 22px 16px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  h2 {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-xl);
    margin: 0;
  }
  .lead {
    color: var(--muted);
    font-size: var(--fs-sm);
    margin: 0 0 10px;
    line-height: 1.5;
  }
  .preset {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    text-align: left;
    padding: 12px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: var(--surface);
  }
  .preset.active {
    border-color: color-mix(in srgb, var(--accent) 60%, var(--line));
    background: color-mix(in srgb, var(--accent) 6%, var(--surface));
  }
  .pmain {
    display: flex;
    gap: 12px;
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    padding: 0;
    text-align: left;
  }
  .pi {
    flex: none;
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    border-radius: 10px;
    background: var(--surface-3);
    color: var(--lh);
  }
  .pi.builtin {
    color: var(--rh);
  }
  .pt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  .pn {
    font-weight: 650;
  }
  .pm {
    font-size: var(--fs-xs);
    color: var(--muted);
    line-height: 1.4;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pact {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 4px;
  }
  .on {
    font-size: 10.5px;
    font-weight: 650;
    color: var(--accent);
    padding: 2px 7px;
    border-radius: 6px;
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    white-space: nowrap;
  }
  .ic {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    border: 0;
    background: none;
    color: var(--faint);
  }
  .ic:hover {
    background: var(--surface-3);
    color: var(--text);
  }
  .rn {
    background: var(--surface-2);
    border: 1px solid var(--accent);
    border-radius: 6px;
    padding: 3px 6px;
  }
  .danger,
  .ghost {
    font-size: var(--fs-xs);
    border-radius: 7px;
    padding: 4px 9px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
  }
  .danger {
    background: var(--wrong);
    border-color: var(--wrong);
    color: #fff;
  }
  .wizard {
    min-width: 0;
    min-height: 0;
    overflow-y: auto;
    position: relative;
  }
  .setup {
    max-width: 640px;
    padding: 36px 40px;
  }
  .eyebrow {
    font-family: var(--font-display);
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--accent);
  }
  h1 {
    font-family: var(--font-display);
    font-weight: 600;
    font-size: 30px;
    line-height: 1.15;
    letter-spacing: -0.015em;
    margin: 8px 0 18px;
    text-wrap: balance;
  }
  .steps {
    margin: 0 0 24px;
    padding-left: 20px;
    display: grid;
    gap: 8px;
    color: var(--muted);
    line-height: 1.5;
    max-width: 62ch;
  }
  .steps b {
    color: var(--text);
  }
  .form {
    display: grid;
    grid-template-columns: 170px 1fr;
    align-items: center;
    gap: 12px 16px;
    padding: 18px;
    border-radius: 14px;
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .form label,
  .flab {
    font-size: var(--fs-sm);
    font-weight: 560;
  }
  .form input,
  .savename {
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 7px 10px;
  }
  .rr {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .note {
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .go {
    display: flex;
    align-items: center;
    gap: 16px;
    margin: 20px 0 14px;
  }
  .start,
  .primary {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    border: 0;
    border-radius: 11px;
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 650;
    padding: 11px 18px;
  }
  .start:disabled {
    opacity: 0.5;
  }
  .est {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .mon {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0 0 14px;
  }
  .mon label {
    font-size: var(--fs-sm);
    font-weight: 560;
    cursor: pointer;
  }
  .mon label span {
    display: block;
    font-weight: 400;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .run-mon {
    margin: 0 0 0 auto;
  }
  .tips {
    color: var(--faint);
    font-size: var(--fs-xs);
    line-height: 1.55;
    max-width: 62ch;
  }
  .run {
    display: grid;
    grid-template-rows: auto auto 1fr;
    height: 100%;
    min-height: 520px;
  }
  .readout {
    display: flex;
    align-items: center;
    gap: 32px;
    padding: 32px 40px 16px;
  }
  .ring {
    --p: 0;
    flex: none;
    width: 168px;
    height: 168px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background:
      radial-gradient(closest-side, var(--bg) 86%, transparent 87%),
      conic-gradient(var(--accent) calc(var(--p) * 360deg), var(--surface-3) 0);
  }
  .big {
    font-family: var(--font-display);
    font-weight: 700;
    font-size: 46px;
    letter-spacing: -0.02em;
  }
  .rtext {
    flex: 1;
    min-width: 0;
    max-width: 560px;
  }
  .msg {
    font-size: var(--fs-lg);
    font-weight: 560;
    margin: 8px 0 16px;
    line-height: 1.4;
  }
  .msg.review {
    color: var(--warn);
  }
  .meter,
  .prog {
    height: 6px;
    border-radius: 6px;
    background: var(--surface-3);
    overflow: hidden;
    margin-bottom: 8px;
  }
  .meter i,
  .prog i {
    display: block;
    height: 100%;
    border-radius: inherit;
    transition: width 0.08s linear;
  }
  .meter i {
    background: var(--accent);
  }
  .meter {
    position: relative;
    margin-bottom: 4px;
  }
  .meter.clip i {
    background: var(--wrong);
  }
  .nmark {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    background: var(--muted);
    opacity: 0.7;
  }
  .lvltext {
    font-size: var(--fs-xs);
    color: var(--faint);
    margin-bottom: 8px;
    min-height: 1.3em;
  }
  .clipmsg {
    color: var(--wrong);
    font-weight: 600;
  }
  .prog i {
    background: linear-gradient(90deg, var(--rh), var(--lh));
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    padding: 0 40px 20px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    border-radius: 10px;
    padding: 8px 14px;
    font-size: var(--fs-sm);
    font-weight: 560;
  }
  .actions button.primary {
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
  }
  .actions button:disabled {
    opacity: 0.4;
  }
  .actions .ghost {
    background: none;
    border-color: transparent;
    color: var(--muted);
  }
  .kb {
    position: relative;
    min-height: 220px;
    border-top: 1px solid var(--line);
  }
  /* inside the settings drawer: one column when there is no room for two */
  @container (max-width: 820px) {
    .inst.embedded {
      grid-template-columns: 1fr;
      height: auto;
    }
    .embedded .list {
      border-right: 0;
      border-bottom: 1px solid var(--line);
      overflow: visible;
      padding: 18px 20px;
    }
    .embedded .wizard {
      overflow: visible;
    }
    .embedded .setup {
      padding: 22px 20px 28px;
    }
    .embedded h1 {
      font-size: 23px;
    }
    .embedded .form {
      grid-template-columns: 1fr;
      gap: 8px;
    }
    .embedded .flab,
    .embedded .form label {
      margin-top: 4px;
    }
    .embedded .readout {
      flex-direction: column;
      align-items: flex-start;
      gap: 16px;
      padding: 22px 20px 12px;
    }
    .embedded .ring {
      width: 120px;
      height: 120px;
    }
    .embedded .big {
      font-size: 36px;
    }
    .embedded .actions {
      padding: 0 20px 16px;
    }
  }
</style>
