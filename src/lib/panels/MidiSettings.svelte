<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import Field from '../ui/Field.svelte'
  import Icon from '../ui/Icon.svelte'
  import ModeCards from '../ui/ModeCards.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Select from '../ui/Select.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'

  const c = $derived(app.config.midi)
  const outs = $derived((app.devices?.midi_outputs ?? []).map((p) => ({ value: p, label: p })))
  const ins = $derived((app.devices?.midi_inputs ?? []).map((p) => ({ value: p, label: p })))
  const hasLoop = $derived((app.devices?.midi_outputs ?? []).some((p) => /loop|virtual/i.test(p)))
</script>

<ModeCards
  value={c.source}
  onchange={(v) => app.update((x) => (x.midi.source = v))}
  options={[
    { value: 'mic', title: t('midi.mic_title'), text: t('midi.mic_text'), icon: 'mic' },
    { value: 'midi', title: t('midi.midi_title'), text: t('midi.midi_text'), icon: 'midi' },
  ]}
/>

<Field label={t('midi.out')} hint={t('midi.out_hint')} for="m-out">
  <div class="row">
    <Select id="m-out" value={c.out_port} placeholder={t('midi.out_none')} options={outs} onchange={(v) => app.update((x) => (x.midi.out_port = v))} />
    <button type="button" class="icon" title={t('common.refresh')} aria-label={t('midi.refresh_aria')} onclick={() => app.refreshDevices()}><Icon name="restart" size={15} /></button>
  </div>
</Field>
{#if !hasLoop}
  <p class="tip">
    <Icon name="info" size={14} /> {t('midi.loop_tip1')} <b>loopMIDI</b> {t('midi.loop_tip2')}
  </p>
{/if}
{#if c.source === 'midi'}
  <Field label={t('midi.in')} for="m-in">
    <Select id="m-in" value={app.config.midi_in_port} placeholder={t('common.not_selected')} options={ins} onchange={(v) => app.update((x) => (x.midi_in_port = v))} />
  </Field>
{/if}
<Field label={t('midi.local_sound')} hint={t('midi.local_sound_hint')} for="m-local">
  <Toggle id="m-local" checked={c.local_sound} onchange={(v) => app.update((x) => (x.midi.local_sound = v))} />
</Field>
<Field label={t('midi.vel')} for="m-vel">
  <Segmented
    id="m-vel"
    size="sm"
    value={c.velocity}
    onchange={(v) => app.update((x) => (x.midi.velocity = v))}
    options={[
      { value: 'dynamic', label: t('midi.vel_dyn') },
      { value: 'fixed', label: t('midi.vel_fix') },
    ]}
  />
</Field>
{#if c.velocity === 'fixed'}
  <Field label={t('midi.vel_val')} for="m-fixed">
    <Slider id="m-fixed" min={1} max={127} step={1} value={c.fixed_velocity} onchange={(v) => app.update((x) => (x.midi.fixed_velocity = v))} format={(v) => String(v)} />
  </Field>
{/if}
<Field label={t('qw.transpose')} for="m-tr">
  <Slider id="m-tr" min={-24} max={24} step={1} value={c.transpose} onchange={(v) => app.update((x) => (x.midi.transpose = v))} format={(v) => (v > 0 ? '+' : '') + v} />
</Field>
<Field label={t('midi.channel')} for="m-ch">
  <Slider id="m-ch" min={0} max={15} step={1} value={c.channel} onchange={(v) => app.update((x) => (x.midi.channel = v))} format={(v) => String(v + 1)} />
</Field>

<style>
  .row {
    display: flex;
    gap: 6px;
    width: 100%;
  }
  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 34px;
    border-radius: 8px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--muted);
  }
  .tip {
    display: flex;
    gap: 8px;
    align-items: flex-start;
    font-size: var(--fs-xs);
    line-height: 1.5;
    color: var(--muted);
    background: color-mix(in srgb, var(--warn) 9%, var(--surface-2));
    border: 1px solid color-mix(in srgb, var(--warn) 30%, var(--line));
    padding: 9px 11px;
    border-radius: 10px;
    margin: 4px 0 6px;
  }
  .tip :global(svg) {
    flex: none;
    margin-top: 2px;
    color: var(--warn);
  }
</style>
