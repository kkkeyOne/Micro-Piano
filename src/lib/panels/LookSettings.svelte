<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import type { Visual } from '../types'
  import Field from '../ui/Field.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import StylePicker, { styleSub } from '../ui/StylePicker.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'

  const accents = $derived([
    { id: 'aurora', name: t('accent.aurora'), a: '#36e2c8', b: '#c77dff' },
    { id: 'ember', name: t('accent.ember'), a: '#ff8a5c', b: '#ff5ca8' },
    { id: 'glacier', name: t('accent.glacier'), a: '#5cc8ff', b: '#8d8cff' },
  ])
  const v = $derived(app.config.visual)
  const setV = (fn: (x: Visual) => void) => app.update((c) => fn(c.visual))
</script>

<div class="group">
  <div class="gl">{t('look.style_group')}</div>
  <Field label={t('look.style')} hint={styleSub(v.style)} for="vis-style">
    <StylePicker id="vis-style" value={v.style} onchange={(x) => setV((c) => (c.style = x))} />
  </Field>
</div>

<div class="group">
  <div class="gl">{t('look.effects')}</div>
  <Field label={t('look.glow')} for="vis-glow">
    <Slider id="vis-glow" value={v.glow} max={1.5} onchange={(x) => setV((c) => (c.glow = x))} format={(x) => Math.round(x * 100) + '%'} />
  </Field>
  <Field label={t('look.key_glow')} hint={t('look.key_glow_hint')} for="vis-keyglow">
    <Slider id="vis-keyglow" value={v.key_glow ?? 1} max={1.5} onchange={(x) => setV((c) => (c.key_glow = x))} format={(x) => Math.round(x * 100) + '%'} />
  </Field>
  <Field label={t('look.fx_glow')} hint={t('look.fx_glow_hint')} for="vis-fxglow">
    <Slider id="vis-fxglow" value={v.fx_glow ?? 1} max={1.5} onchange={(x) => setV((c) => (c.fx_glow = x))} format={(x) => Math.round(x * 100) + '%'} />
  </Field>
  <Field label={t('look.fx_len')} hint={t('look.fx_len_hint')} for="vis-fx">
    <Slider id="vis-fx" value={v.fx_len} min={0.25} max={2} step={0.05} onchange={(x) => setV((c) => (c.fx_len = x))} format={(x) => Math.round(x * 100) + '%'} />
  </Field>
  <Field label={t('look.sparks')} for="vis-sparks">
    <Segmented
      id="vis-sparks"
      size="sm"
      value={v.sparks}
      onchange={(x) => setV((c) => (c.sparks = x))}
      options={[
        { value: 0, label: t('look.sparks_few') },
        { value: 1, label: t('look.sparks_norm') },
        { value: 2, label: t('look.sparks_many') },
      ]}
    />
  </Field>
  <Field label={t('look.bg_dust')} for="vis-dust">
    <Toggle id="vis-dust" checked={v.bg_dust} onchange={(x) => setV((c) => (c.bg_dust = x))} />
  </Field>
  {#if v.style === 'trail'}
    <Field label={t('look.note_particles')} hint={t('look.note_particles_hint')} for="vis-np">
      <Toggle id="vis-np" checked={v.note_particles} onchange={(x) => setV((c) => (c.note_particles = x))} />
    </Field>
  {/if}
</div>

<div class="group">
  <div class="gl">{t('look.colors')}</div>
  <div class="accents">
    {#each accents as a (a.id)}
      <button type="button" class:on={app.config.accent === a.id} onclick={() => app.update((x) => (x.accent = a.id))}>
        <span class="sw" style="--a:{a.a};--b:{a.b}"></span>
        <span>{a.name}</span>
      </button>
    {/each}
  </div>
  <p class="hint">{t('look.colors_hint')}</p>
</div>

<div class="group last">
  <div class="gl">{t('look.theme')}</div>
  <Segmented
    id="vis-theme"
    value={app.config.theme === 'light' ? 'night' : app.config.theme}
    onchange={(th) => app.update((x) => (x.theme = th))}
    options={[
      { value: 'night', label: t('look.theme_night') },
      { value: 'oled', label: t('look.theme_oled') },
      { value: 'light', label: t('look.theme_light'), hint: t('look.theme_light_hint'), disabled: true },
    ]}
  />
  <p class="hint">{t('look.theme_light_note')}</p>
</div>

<style>
  .group {
    padding: 6px 0 12px;
    border-bottom: 1px solid var(--line);
    margin-bottom: 8px;
  }
  .group.last {
    border-bottom: 0;
  }
  .gl {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 4px 0 8px;
  }
  .accents {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
  }
  .accents button {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 10px 6px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .accents button.on {
    border-color: var(--text);
    color: var(--text);
  }
  .sw {
    width: 44px;
    height: 16px;
    border-radius: 6px;
    background: linear-gradient(90deg, var(--a) 50%, var(--b) 50%);
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--faint);
    margin: 8px 0 0;
  }
</style>
