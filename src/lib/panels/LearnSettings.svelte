<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { label as keyLabel } from '../hotkey'
  import Field from '../ui/Field.svelte'
  import ModeCards from '../ui/ModeCards.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Select from '../ui/Select.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'
  import { noteName } from '../render/keyboard'

  const c = $derived(app.config.learn)
  const hk = $derived(app.config.qwerty.hotkey)
  const splitOptions = Array.from({ length: 25 }, (_, i) => 48 + i).map((n) => ({ value: String(n), label: noteName(n) }))
</script>

<ModeCards
  value={c.mode}
  onchange={(v) => app.update((x) => (x.learn.mode = v))}
  options={[
    { value: 'wait', title: t('learn.wait'), text: t('learn.wait_text'), icon: 'hand' },
    { value: 'free', title: t('learn.free'), text: t('learn.free_text'), icon: 'speed' },
    { value: 'listen', title: t('learn.listen'), text: t('learn.listen_text'), icon: 'wave' },
  ]}
/>

<Field label={t('learn.input')} for="learn-input">
  <Segmented
    id="learn-input"
    size="sm"
    value={c.input}
    onchange={(v) => app.update((x) => (x.learn.input = v))}
    options={[
      { value: 'mic', label: t('learn.input_mic') },
      { value: 'midi', label: t('learn.input_midi') },
      { value: 'keyboard', label: t('learn.input_kb') },
    ]}
  />
</Field>
<Field label={t('learn.labels')} for="learn-labels">
  <Segmented
    id="learn-labels"
    size="sm"
    value={c.labels}
    onchange={(v) => app.update((x) => (x.learn.labels = v))}
    options={[
      { value: 'auto', label: t('common.auto') },
      { value: 'none', label: t('common.none') },
      { value: 'notes', label: 'C4' },
      { value: 'qwerty', label: 'QWERTY' },
    ]}
  />
</Field>
<Field label={c.input === 'keyboard' ? t('learn.send_keys_kb') : t('learn.send_keys')} for="learn-keys">
  <span class="tog-hk">
    {#if hk}
      <button type="button" class="kbd mono" title={t('learn.send_keys_hint', { key: keyLabel(hk) })} onclick={() => app.openSettings('binds')}>{keyLabel(hk)}</button>
    {/if}
    <Toggle id="learn-keys" checked={c.send_keys} onchange={(v) => app.update((x) => (x.learn.send_keys = v))} />
  </span>
</Field>
<Field label={t('learn.send_auto')} for="learn-auto">
  <Toggle id="learn-auto" checked={c.send_auto} onchange={(v) => app.update((x) => (x.learn.send_auto = v))} />
</Field>
{#if c.send_auto}
  <Field label={t('learn.auto_sustain')} hint={t('learn.auto_sustain_hint')} for="learn-autosus">
    <Toggle id="learn-autosus" checked={c.auto_sustain ?? true} onchange={(v) => app.update((x) => (x.learn.auto_sustain = v))} />
  </Field>
{/if}
<Field label={t('learn.hands')} for="learn-hands">
  <Segmented
    id="learn-hands"
    size="sm"
    value={c.hands}
    onchange={(v) => app.update((x) => (x.learn.hands = v))}
    options={[
      { value: 'both', label: t('learn.hands_both') },
      { value: 'left', label: t('learn.hands_left') },
      { value: 'right', label: t('learn.hands_right') },
    ]}
  />
</Field>
<Field label={t('learn.other_hand')} hint={t('learn.other_hand_hint')} for="learn-other">
  <Toggle id="learn-other" checked={c.play_other_hand} onchange={(v) => app.update((x) => (x.learn.play_other_hand = v))} />
</Field>
<Field label={t('learn.speed')} for="learn-speed">
  <Slider id="learn-speed" min={0.25} max={1.5} step={0.05} value={c.speed} onchange={(v) => app.update((x) => (x.learn.speed = v))} format={(v) => Math.round(v * 100) + '%'} />
</Field>
<Field label={t('learn.lookahead')} hint={t('learn.lookahead_hint')} for="learn-look">
  <Slider id="learn-look" min={1.5} max={6} step={0.25} value={c.lookahead} onchange={(v) => app.update((x) => (x.learn.lookahead = v))} format={(v) => `${v.toFixed(1)} ${t('common.s')}`} />
</Field>
<Field label={t('learn.metronome')} for="learn-metro">
  <Toggle id="learn-metro" checked={c.metronome} onchange={(v) => app.update((x) => (x.learn.metronome = v))} />
</Field>
<Field label={t('learn.input_sound')} hint={t('learn.input_sound_hint')} for="learn-sound">
  <Toggle id="learn-sound" checked={c.input_sound} onchange={(v) => app.update((x) => (x.learn.input_sound = v))} />
</Field>
<Field label={t('learn.split')} hint={t('learn.split_hint')} for="learn-split">
  <Select id="learn-split" value={String(c.split_note)} options={splitOptions} onchange={(v) => app.update((x) => (x.learn.split_note = Number(v ?? 60)))} />
</Field>

<style>
  .tog-hk {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .kbd {
    padding: 2px 7px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: var(--fs-xs);
    font-weight: 700;
    line-height: 1.3;
  }
  .kbd:hover {
    color: var(--text);
    border-color: var(--muted);
  }
</style>
