<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { noteName } from '../render/keyboard'
  import Field from '../ui/Field.svelte'
  import Icon from '../ui/Icon.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Select from '../ui/Select.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'

  let { onCalibrate }: { onCalibrate: () => void } = $props()
  const d = $derived(app.config.detector)
  // a saved device that is unplugged stays visible (instead of a blank field)
  function devOptions(list: string[] | undefined, saved: string | null) {
    const opts = (list ?? []).map((p) => ({ value: p, label: p }))
    if (saved && !opts.some((o) => o.value === saved)) opts.unshift({ value: saved, label: `${saved} — ${t('common.not_connected')}` })
    return opts
  }
  const inputs = $derived(devOptions(app.devices?.audio_inputs, app.config.audio_input))
  const outs = $derived(devOptions(app.devices?.audio_outputs, app.config.audio_output))
  const appOuts = $derived(devOptions(app.devices?.audio_outputs, app.config.friends_output))
  const voiceIns = $derived(devOptions(app.devices?.audio_inputs, app.config.friends_mic_input))
  // a virtual cable (VB-CABLE, VoiceMeeter…) lets other apps receive the mixed audio as a mic
  const hasCable = $derived((app.devices?.audio_outputs ?? []).some((n) => /cable|voicemeeter/i.test(n)))
  const profiles = $derived([{ value: 'default', label: t('profile.default') }, ...app.profiles.map((p) => ({ value: p.id, label: p.name }))])
  const noteOpts = Array.from({ length: 88 }, (_, i) => 21 + i).map((n) => ({ value: String(n), label: noteName(n) }))
  let advanced = $state(false)
</script>

<Field label={t('mic.input')} for="mic-dev" narrow>
  <div class="row">
    <button
      type="button"
      class="icon micmute"
      class:muted={app.config.mic_muted}
      aria-pressed={app.config.mic_muted}
      aria-label={app.config.mic_muted ? t('mic.unmute') : t('mic.mute')}
      title={app.config.mic_muted ? t('mic.muted_title') : t('mic.mute')}
      onclick={() => app.update((x) => (x.mic_muted = !x.mic_muted))}><Icon name={app.config.mic_muted ? 'micoff' : 'mic'} size={15} /></button
    >
    <Select id="mic-dev" value={app.config.audio_input} placeholder={t('common.system') + (app.devices?.default_input ? ` (${app.devices.default_input})` : '')} options={inputs} onchange={(v) => app.update((x) => (x.audio_input = v))} />
    <button type="button" class="icon" aria-label={t('mic.refresh_aria')} title={t('common.refresh')} onclick={() => app.refreshDevices()}><Icon name="restart" size={15} /></button>
  </div>
</Field>
{#if app.config.mic_muted}
  <p class="err">{t('mic.muted_err')}</p>
{:else if app.status?.mic_error}
  <p class="err">{t('mic.open_err', { err: app.status.mic_error })}</p>
{:else if app.config.audio_input && app.devices && !app.devices.audio_inputs.includes(app.config.audio_input) && app.status?.mic}
  <p class="note-dev">{t('mic.fallback_dev')} <b>{app.status.mic}</b></p>
{/if}
<Field label={t('mic.piano_sound')} hint={t('mic.piano_sound_hint')} for="mic-piano">
  <Toggle id="mic-piano" checked={app.config.piano_sound ?? true} onchange={(v) => app.update((x) => (x.piano_sound = v))} />
</Field>
<Field label={t('mic.out')} hint={t('mic.out_hint')} for="mic-out">
  <Select id="mic-out" value={app.config.audio_output} placeholder={t('common.system_n')} options={outs} onchange={(v) => app.update((x) => (x.audio_output = v))} />
</Field>
{#if app.status?.out_error}
  <p class="err">{t('mic.out_err', { err: app.status.out_error })}</p>
{:else if app.config.volume < 0.02}
  <p class="mute">
    <span>{t('mic.vol_zero')}</span>
    <button type="button" onclick={() => app.update((x) => (x.volume = 0.8))}>{t('mic.vol_enable')}</button>
  </p>
{/if}
<Field label={t('mic.ch')} hint={t('mic.ch_hint')} for="mic-ch">
  <Segmented
    id="mic-ch"
    size="sm"
    value={app.config.input_channel ?? 'auto'}
    onchange={(v) => app.update((x) => (x.input_channel = v))}
    options={[
      { value: 'auto', label: t('common.auto') },
      { value: 'left', label: t('mic.ch_left') },
      { value: 'right', label: t('mic.ch_right') },
      { value: 'mix', label: t('mic.ch_mix') },
    ]}
  />
</Field>
<Field label={t('mic.mon')} hint={t('mic.mon_hint')} for="mic-mon">
  <Toggle id="mic-mon" checked={app.config.monitor} onchange={(v) => app.update((x) => (x.monitor = v))} />
</Field>
{#if app.config.monitor}
  <Field label={t('mic.mon_vol')} for="mic-monvol">
    <Slider id="mic-monvol" max={2} value={app.config.monitor_volume} onchange={(v) => app.update((x) => (x.monitor_volume = v))} format={(v) => Math.round(v * 100) + '%'} />
  </Field>
{/if}

<div class="sub">{t('mic.det_section')}</div>
<Field label={t('mic.instrument')} hint={t('mic.instrument_hint')} for="mic-prof">
  <div class="row">
    <Select id="mic-prof" value={app.config.active_profile} options={profiles} onchange={(v) => app.update((x) => (x.active_profile = v ?? 'default'))} />
    <button type="button" class="cal" onclick={onCalibrate}>{t('mic.calibrate')}</button>
  </div>
</Field>
<Field label={t('mic.sens')} hint={t('mic.sens_hint')} for="mic-sens">
  <Slider id="mic-sens" value={d.sensitivity} onchange={(v) => app.update((x) => (x.detector.sensitivity = v))} format={(v) => Math.round(v * 100) + '%'} />
</Field>
<Field
  label={t('mic.vf')}
  hint={d.voice_filter === 0 ? t('mic.vf_0') : d.voice_filter === 2 ? t('mic.vf_2') : t('mic.vf_1')}
  for="mic-vf"
>
  <Segmented
    id="mic-vf"
    size="sm"
    value={d.voice_filter ?? 1}
    onchange={(v) => app.update((x) => (x.detector.voice_filter = v))}
    options={[
      { value: 0, label: t('common.off') },
      { value: 1, label: t('mic.vf_norm') },
      { value: 2, label: t('mic.vf_strict') },
    ]}
  />
</Field>
<Field label={t('mic.range')} hint={t('mic.range_hint')} for="mic-lo">
  <div class="row">
    <Select id="mic-lo" value={String(d.note_lo)} options={noteOpts} onchange={(v) => app.update((x) => (x.detector.note_lo = Number(v ?? 21)))} />
    <span class="dash">–</span>
    <Select id="mic-hi" value={String(d.note_hi)} options={noteOpts} onchange={(v) => app.update((x) => (x.detector.note_hi = Number(v ?? 108)))} />
  </div>
</Field>
<Field label={t('mic.a4')} hint={t('mic.a4_hint')} for="mic-a4">
  <Slider id="mic-a4" min={425} max={455} step={0.5} value={d.a4} onchange={(v) => app.update((x) => (x.detector.a4 = v))} format={(v) => `${v.toFixed(1)} ${t('common.hz')}`} />
</Field>

<button type="button" class="more" onclick={() => (advanced = !advanced)} aria-expanded={advanced}>
  <span class="chev" class:open={advanced}><Icon name="chevron" size={14} /></span> {t('mic.advanced')}
</button>
{#if advanced}
  <Field label={t('mic.rel')} for="mic-rel">
    <Slider id="mic-rel" min={0.05} max={0.5} value={d.rel_threshold} onchange={(v) => app.update((x) => (x.detector.rel_threshold = v))} format={(v) => Math.round(v * 100) + '%'} />
  </Field>
  <Field label={t('mic.harm')} hint={t('mic.harm_hint')} for="mic-harm">
    <Slider id="mic-harm" min={0.1} max={0.8} value={d.harmonic_reject} onchange={(v) => app.update((x) => (x.detector.harmonic_reject = v))} format={(v) => v.toFixed(2)} />
  </Field>
  <Field label={t('mic.conf')} hint={t('mic.conf_hint')} for="mic-conf">
    <Slider id="mic-conf" min={1} max={6} step={1} value={d.confirm_frames} onchange={(v) => app.update((x) => (x.detector.confirm_frames = v))} format={(v) => `~${Math.round(v * 5.3)} ${t('common.ms')}`} />
  </Field>
  <Field label={t('mic.echo')} hint={t('mic.echo_hint')} for="mic-echo">
    <Slider id="mic-echo" min={40} max={300} step={10} value={d.echo_guard_ms} onchange={(v) => app.update((x) => (x.detector.echo_guard_ms = v))} format={(v) => `${v} ${t('common.ms')}`} />
  </Field>
  <Field label={t('mic.sp')} hint={t('mic.sp_hint')} for="mic-sp">
    <Slider id="mic-sp" min={0} max={1.5} value={d.sparsity} onchange={(v) => app.update((x) => (x.detector.sparsity = v))} format={(v) => v.toFixed(2)} />
  </Field>
{/if}

<div class="sub">{t('mic.apps_section')}</div>
<Field label={t('mic.apps_out')} hint={t('mic.apps_out_hint')} for="fr-out">
  <Select id="fr-out" value={app.config.friends_output} placeholder={t('common.disabled')} options={appOuts} onchange={(v) => app.update((x) => (x.friends_output = v))} />
</Field>
{#if !app.config.friends_output && app.devices && !hasCable}
  <p class="tip">{t('mic.apps_no_cable')} <b>vb-audio.com/Cable</b>{t('mic.apps_no_cable_after')}</p>
{/if}
{#if app.config.friends_output}
  {#if app.status?.friends_error}
    <p class="err">{t('mic.apps_err', { err: app.status.friends_error })}</p>
  {:else if app.config.friends_output === (app.config.audio_output ?? app.status?.out)}
    <p class="note-dev">{t('mic.apps_same')}</p>
  {/if}
  <Field label={t('mic.apps_vol')} for="fr-vol">
    <Slider id="fr-vol" max={2} value={app.config.friends_volume} onchange={(v) => app.update((x) => (x.friends_volume = v))} format={(v) => Math.round(v * 100) + '%'} />
  </Field>
  <Field label={t('mic.apps_mix_mic')} hint={t('mic.apps_mix_mic_hint')} for="fr-mic">
    <Toggle id="fr-mic" checked={app.config.friends_mic} onchange={(v) => app.update((x) => (x.friends_mic = v))} />
  </Field>
  {#if app.config.friends_mic}
    <Field label={t('mic.apps_voice_mic')} hint={t('mic.apps_voice_mic_hint')} for="fr-micdev">
      <Select id="fr-micdev" value={app.config.friends_mic_input} placeholder={t('common.system')} options={voiceIns} onchange={(v) => app.update((x) => (x.friends_mic_input = v))} />
    </Field>
    <Field label={t('mic.apps_voice_vol')} for="fr-micvol">
      <Slider id="fr-micvol" max={2} value={app.config.friends_mic_volume} onchange={(v) => app.update((x) => (x.friends_mic_volume = v))} format={(v) => Math.round(v * 100) + '%'} />
    </Field>
  {/if}
  <p class="tip">{t('mic.apps_tip')}</p>
{/if}

<p class="foot mono">
  {app.status?.mic_sr ? `${(app.status.mic_sr / 1000).toFixed(1)} ${t('common.khz')}` : '—'} · {t('mic.foot_cpu', { cpu: Math.round((app.status?.cpu ?? 0) * 100) })}
</p>

<style>
  .mute {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin: -2px 0 6px;
    padding: 8px 10px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--warn) 10%, transparent);
    border: 1px solid color-mix(in srgb, var(--warn) 40%, var(--line));
    font-size: var(--fs-xs);
    color: var(--warn);
    line-height: 1.4;
  }
  .mute button {
    flex: none;
    border: 0;
    border-radius: 7px;
    padding: 5px 10px;
    background: var(--warn);
    color: #1a1204;
    font-weight: 650;
    font-size: var(--fs-xs);
  }
  .sub {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 14px 0 6px;
    margin-top: 6px;
    border-top: 1px solid var(--line);
  }
  .tip {
    margin: -2px 0 8px;
    font-size: var(--fs-xs);
    color: var(--muted);
    line-height: 1.45;
  }
  .tip b {
    color: var(--text);
    font-weight: 600;
  }
  .micmute.muted {
    color: var(--wrong);
    border-color: color-mix(in srgb, var(--wrong) 55%, var(--line));
    background: color-mix(in srgb, var(--wrong) 14%, var(--surface-2));
  }
  .note-dev {
    margin: -2px 0 6px;
    font-size: var(--fs-xs);
    color: var(--warn);
    line-height: 1.4;
  }
  .note-dev b {
    font-weight: 600;
    color: var(--text);
  }
  .row {
    display: flex;
    gap: 6px;
    align-items: center;
    width: 100%;
  }
  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    height: 32px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--muted);
  }
  .cal {
    flex: none;
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 650;
    font-size: var(--fs-sm);
    border-radius: 8px;
    padding: 7px 11px;
  }
  .dash {
    color: var(--faint);
  }
  .err {
    font-size: var(--fs-xs);
    color: var(--wrong);
    margin: 0 0 6px;
  }
  .more {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: none;
    color: var(--muted);
    font-size: var(--fs-sm);
    padding: 10px 0 4px;
  }
  .chev {
    display: inline-grid;
    transition: transform 0.15s var(--ease);
  }
  .chev.open {
    transform: rotate(90deg);
  }
  .foot {
    margin: 10px 0 0;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
</style>
