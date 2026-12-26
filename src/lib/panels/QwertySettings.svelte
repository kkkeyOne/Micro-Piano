<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { label as keyLabel } from '../hotkey'
  import Field from '../ui/Field.svelte'
  import Icon from '../ui/Icon.svelte'
  import ModeCards from '../ui/ModeCards.svelte'
  import Segmented from '../ui/Segmented.svelte'
  import Slider from '../ui/Slider.svelte'
  import Toggle from '../ui/Toggle.svelte'

  const c = $derived(app.config.qwerty)
  let newTarget = $state('')

  function addTarget() {
    const val = newTarget.trim()
    if (!val) return
    const name = val.toLowerCase().endsWith('.exe') ? val : val + '.exe'
    app.update((x) => {
      if (!x.qwerty.targets.some((v) => v.toLowerCase() === name.toLowerCase())) x.qwerty.targets.push(name)
    })
    newTarget = ''
  }
  function useCurrent() {
    const fg = app.status?.fg_exe
    if (fg && !/^micro-?(qwerty|piano)/i.test(fg)) {
      newTarget = fg
      addTarget()
    }
  }
</script>

<ModeCards
  value={c.source}
  onchange={(v) => app.update((x) => (x.qwerty.source = v))}
  options={[
    { value: 'mic', title: t('qw.mic_title'), text: t('qw.mic_text'), icon: 'mic' },
    { value: 'midi', title: t('qw.midi_title'), text: t('qw.midi_text'), icon: 'midi' },
  ]}
/>

<Field label={t('qw.local_sound')} hint={t('qw.local_sound_hint')} for="q-sound">
  <Toggle id="q-sound" checked={c.local_sound ?? false} onchange={(v) => app.update((x) => (x.qwerty.local_sound = v))} />
</Field>
<Field label={t('qw.layout')} for="q-layout">
  <Segmented
    id="q-layout"
    size="sm"
    value={c.layout_auto ? 'auto' : c.layout}
    onchange={(v) =>
      app.update((x) => {
        x.qwerty.layout_auto = v === 'auto'
        if (v !== 'auto') x.qwerty.layout = v
      })}
    options={[
      { value: 'auto', label: t('common.auto'), hint: t('qw.layout_auto_hint') },
      { value: 'roblox61', label: t('qw.layout61'), hint: t('qw.layout61_hint') },
      { value: 'roblox88', label: t('qw.layout88'), hint: t('qw.layout88_hint') },
    ]}
  />
</Field>
<Field label={t('qw.press')} hint={c.press === 'hold' ? t('qw.press_hold_hint') : t('qw.press_tap_hint')} for="q-press">
  <Segmented
    id="q-press"
    size="sm"
    value={c.press}
    onchange={(v) => app.update((x) => (x.qwerty.press = v))}
    options={[
      { value: 'hold', label: t('qw.hold') },
      { value: 'tap', label: t('qw.tap') },
    ]}
  />
</Field>
{#if c.press === 'tap'}
  <Field label={t('qw.tap_len')} for="q-tap">
    <Slider id="q-tap" min={10} max={150} step={5} value={c.tap_ms} onchange={(v) => app.update((x) => (x.qwerty.tap_ms = v))} format={(v) => `${v} ${t('common.ms')}`} />
  </Field>
{/if}
<Field label={t('qw.oor')} for="q-oor">
  <Segmented
    id="q-oor"
    size="sm"
    value={c.out_of_range}
    onchange={(v) => app.update((x) => (x.qwerty.out_of_range = v))}
    options={[
      { value: 'fold', label: t('qw.fold') },
      { value: 'skip', label: t('qw.skip') },
    ]}
  />
</Field>
<Field label={t('qw.transpose')} hint={t('qw.transpose_hint')} for="q-tr">
  <Slider id="q-tr" min={-12} max={12} step={1} value={c.transpose} onchange={(v) => app.update((x) => (x.qwerty.transpose = v))} format={(v) => (v > 0 ? '+' : '') + v} />
</Field>
<Field label={t('qw.target')} hint={t('qw.target_hint')} for="q-target">
  <Segmented
    id="q-target"
    size="sm"
    value={c.target_mode}
    onchange={(v) => app.update((x) => (x.qwerty.target_mode = v))}
    options={[
      { value: 'list', label: t('qw.target_list') },
      { value: 'any', label: t('qw.target_any') },
    ]}
  />
</Field>
{#if c.target_mode === 'list'}
  <div class="targets">
    {#each c.targets as tg, i (tg)}
      <span class="chip mono">
        {tg}
        <button type="button" aria-label={t('qw.remove_target', { t: tg })} onclick={() => app.update((x) => x.qwerty.targets.splice(i, 1))}><Icon name="x" size={12} /></button>
      </span>
    {/each}
  </div>
  <div class="add">
    <input id="q-new-target" placeholder="game.exe" bind:value={newTarget} onkeydown={(e) => e.key === 'Enter' && addTarget()} />
    <button type="button" class="btn" onclick={addTarget}>{t('common.add')}</button>
  </div>
  <p class="note">{t('qw.target_note1')} <button type="button" class="link" onclick={useCurrent}>{t('qw.target_use_cur')}</button>. {t('qw.target_active')} <span class="mono">{app.status?.fg_exe || '—'}</span></p>
{/if}
<Field label={t('qw.pause_bind')} hint={t('qw.pause_bind_hint')} for="q-hk">
  <span class="hk">
    <span id="q-hk" class="kbd mono">{keyLabel(c.hotkey)}</span>
    <button type="button" class="link" onclick={() => app.openSettings('binds')}>{t('common.change')}</button>
  </span>
</Field>

<style>
  .hk {
    display: inline-flex;
    align-items: center;
    gap: 10px;
  }
  .targets {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    padding: 4px 0 8px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: var(--fs-xs);
    padding: 3px 4px 3px 9px;
    border-radius: 20px;
    background: var(--surface-3);
    border: 1px solid var(--line);
  }
  .chip button {
    border: 0;
    background: transparent;
    color: var(--muted);
    display: grid;
    place-items: center;
    padding: 2px;
    border-radius: 50%;
  }
  .chip button:hover {
    color: var(--wrong);
  }
  .add {
    display: flex;
    gap: 6px;
  }
  input {
    flex: 1;
    min-width: 0;
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 6px 10px;
    font-size: var(--fs-sm);
  }
  .btn {
    border: 1px solid var(--line-strong);
    background: var(--surface-3);
    border-radius: 8px;
    padding: 6px 12px;
    font-size: var(--fs-sm);
    font-weight: 560;
  }
  .note {
    font-size: var(--fs-xs);
    color: var(--muted);
    margin: 8px 0 4px;
    line-height: 1.5;
  }
  .link {
    border: 0;
    background: none;
    padding: 0;
    color: var(--accent);
    font-size: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .kbd {
    display: inline-block;
    padding: 3px 9px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 3px;
    background: var(--surface-2);
    font-size: var(--fs-sm);
    font-weight: 700;
  }
</style>
