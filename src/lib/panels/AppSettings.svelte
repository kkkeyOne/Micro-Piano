<script lang="ts">
  import { app } from '../state.svelte'
  import { pickFolder } from '../api'
  import { t } from '../i18n.svelte'
  import Field from '../ui/Field.svelte'
  import Icon from '../ui/Icon.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'

  let { onLibraryChanged }: { onLibraryChanged?: () => void } = $props()
  async function addFolder() {
    const f = await pickFolder(t('app.pick_folder'))
    if (!f) return
    app.update((x) => {
      if (!x.library_dirs.includes(f)) x.library_dirs.push(f)
    })
    setTimeout(() => onLibraryChanged?.(), 200)
  }
</script>

<div class="group">
  <div class="gl">{t('gen.lang_group')}</div>
  <Field label={t('gen.lang')} hint={t('gen.lang_hint')} for="set-lang">
    <Segmented
      id="set-lang"
      size="sm"
      value={app.config.language ?? 'auto'}
      onchange={(v) => app.update((x) => (x.language = v))}
      options={[
        { value: 'auto', label: t('common.auto') },
        { value: 'ru', label: 'Русский' },
        { value: 'en', label: 'English' },
      ]}
    />
  </Field>
</div>

<div class="group">
  <div class="gl">{t('gen.window')}</div>
  <Field label={t('gen.top')} hint={t('gen.top_hint')} for="set-top">
    <Toggle id="set-top" checked={app.config.always_on_top} onchange={(v) => app.update((x) => (x.always_on_top = v))} />
  </Field>
</div>

<div class="group">
  <div class="gl">{t('gen.sound')}</div>
  <Field label={t('gen.piano_sound')} hint={t('gen.piano_sound_hint')} for="set-piano">
    <Toggle id="set-piano" checked={app.config.piano_sound ?? true} onchange={(v) => app.update((x) => (x.piano_sound = v))} />
  </Field>
  <Field label={t('gen.piano_vol')} hint={t('gen.piano_vol_hint')} for="set-vol">
    <Slider id="set-vol" value={app.config.volume} max={1.2} onchange={(v) => app.update((x) => (x.volume = v))} format={(v) => Math.round(v * 100) + '%'} />
  </Field>
  <Field label={t('gen.sustain')} hint={t('gen.sustain_hint')} for="set-sus">
    <Toggle id="set-sus" checked={app.config.sustain} onchange={(v) => app.update((x) => (x.sustain = v))} />
  </Field>
  {#if app.config.sustain}
    <Field label={t('gen.sustain_amt')} hint={t('gen.sustain_amt_hint')} for="set-susamt">
      <Slider id="set-susamt" value={app.config.sustain_amount} onchange={(v) => app.update((x) => (x.sustain_amount = v))} format={(v) => Math.round(v * 100) + '%'} />
    </Field>
  {/if}
</div>

<div class="group">
  <div class="gl">{t('gen.midi_dirs')}</div>
  {#each app.config.library_dirs as d, i (d)}
    <div class="dir">
      <Icon name="folder" size={15} />
      <span class="path mono" title={d}>{d}</span>
      <button
        type="button"
        aria-label={t('gen.remove_dir')}
        onclick={() => {
          app.update((x) => x.library_dirs.splice(i, 1))
          setTimeout(() => onLibraryChanged?.(), 200)
        }}><Icon name="x" size={13} /></button
      >
    </div>
  {/each}
  <button type="button" class="add" onclick={addFolder}><Icon name="plus" size={14} /> {t('gen.add_dir')}</button>
</div>

<p class="about">{t('gen.about')}</p>

<style>
  .group {
    padding: 6px 0 12px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 8px;
  }
  .gl {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 4px 0 8px;
  }
  .dir {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 5px 0;
    color: var(--muted);
  }
  .path {
    flex: 1;
    min-width: 0;
    font-size: var(--fs-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
  }
  .dir button {
    border: 0;
    background: none;
    color: var(--faint);
    display: grid;
    place-items: center;
    padding: 4px;
  }
  .add {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 1px dashed var(--line-strong);
    background: none;
    color: var(--muted);
    border-radius: 8px;
    padding: 6px 12px;
    font-size: var(--fs-sm);
    margin-top: 6px;
  }
  .about {
    font-size: var(--fs-xs);
    color: var(--faint);
    margin: 4px 0 0;
    line-height: 1.5;
  }
</style>
