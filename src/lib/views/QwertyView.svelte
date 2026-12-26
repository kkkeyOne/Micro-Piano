<script lang="ts">
  import { app } from '../state.svelte'
  import { api } from '../api'
  import { t } from '../i18n.svelte'
  import { label as keyLabel } from '../hotkey'
  import LiveStage from './LiveStage.svelte'

  const c = $derived(app.config.qwerty)
  const range = $derived<[number, number]>(c.layout === 'roblox88' ? [21, 108] : [36, 96])
  const labels = $derived(app.labels())
  const state = $derived(!c.enabled ? 'paused' : app.status?.target_ok ? 'live' : 'armed')

  async function toggle() {
    await api.toggleQwerty()
  }
</script>

<LiveStage source={c.source} lo={range[0]} hi={range[1]} keyLabels={(n) => labels[n]}>
  {#snippet left()}
    <div class="panel">
      <div class="eyebrow">{c.source === 'mic' ? t('qw.mic_title') : t('qw.midi_title')}</div>
      <button type="button" class="send {state}" onclick={toggle}>
        <span class="led"></span>
        <span class="st">{state === 'paused' ? t('qw.st_paused') : state === 'live' ? t('qw.st_live') : t('qw.st_armed')}</span>
        {#if c.hotkey}<span class="kbd mono">{keyLabel(c.hotkey)}</span>{/if}
      </button>
      <p class="line">
        {#if state === 'live'}
          {t('qw.line_live')} <b class="mono">{app.status?.fg_exe}</b>
        {:else if state === 'armed'}
          {#if c.target_mode === 'list'}
            {t('qw.line_armed_list')} <b class="mono">{app.status?.fg_exe || '—'}</b>
          {:else}
            {t('qw.line_armed_any')}
          {/if}
        {:else}
          {#if c.hotkey}
            {t('qw.line_paused_hk', { hk: keyLabel(c.hotkey) })}
          {:else}
            {t('qw.line_paused_nohk')}
          {/if}
        {/if}
      </p>
      <div class="facts">
        <span>{c.layout === 'roblox88' ? t('qw.fact_88') : t('qw.fact_61')}</span>
        <span>{c.press === 'hold' ? t('qw.fact_hold') : t('qw.fact_tap', { ms: c.tap_ms })}</span>
        {#if c.transpose}<span>{t('qw.fact_semi', { n: (c.transpose > 0 ? '+' : '') + c.transpose })}</span>{/if}
      </div>
    </div>
  {/snippet}
  {#snippet right()}
    <div class="ticker" aria-live="polite">
      <div class="eyebrow r">{t('qw.sent')}</div>
      <div class="caps">
        {#each app.recentKeys as k, i (k.note + '-' + i + '-' + k.label)}
          <span class="cap mono" style="opacity:{1 - i * 0.065}" class:shift={k.label !== k.label.toLowerCase() || /[!@$%^*(]/.test(k.label)}>{k.label.startsWith('Ctrl+') ? '⌃' + k.label.slice(5) : k.label}</span>
        {:else}
          <span class="none">{t('qw.sent_empty')}</span>
        {/each}
      </div>
    </div>
  {/snippet}
</LiveStage>

<style>
  .panel {
    width: 330px;
    padding: 16px 18px;
    border-radius: 16px;
    background: color-mix(in srgb, var(--surface) 86%, transparent);
    border: 1px solid var(--line-strong);
    backdrop-filter: blur(10px);
  }
  .eyebrow {
    font-family: var(--font-display);
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .eyebrow.r {
    text-align: right;
  }
  .send {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    margin: 12px 0 8px;
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    text-align: left;
  }
  .led {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--warn);
    box-shadow: 0 0 10px var(--warn);
    flex: none;
  }
  .send.live .led {
    background: var(--good);
    box-shadow: 0 0 14px var(--good);
  }
  .send.armed .led {
    background: var(--accent);
    box-shadow: 0 0 10px var(--accent);
  }
  .st {
    flex: 1;
    font-family: var(--font-display);
    font-weight: 600;
    font-size: var(--fs-lg);
  }
  .kbd {
    padding: 2px 8px;
    border-radius: 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 3px;
    background: var(--surface);
    font-size: var(--fs-xs);
    font-weight: 700;
    color: var(--muted);
  }
  .line {
    font-size: var(--fs-sm);
    color: var(--muted);
    margin: 0 0 10px;
    line-height: 1.45;
  }
  .line b {
    color: var(--text);
    font-weight: 600;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .facts span {
    font-size: var(--fs-xs);
    color: var(--muted);
    padding: 2px 8px;
    border-radius: 6px;
    background: var(--surface-3);
  }
  .ticker {
    width: 300px;
  }
  .caps {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 6px;
    margin-top: 10px;
  }
  .cap {
    min-width: 34px;
    height: 36px;
    padding: 0 8px;
    display: grid;
    place-items: center;
    border-radius: 8px;
    background: var(--key-white-top);
    color: #141a2a;
    border: 1px solid var(--key-edge);
    border-bottom-width: 4px;
    font-weight: 700;
    font-size: 15px;
  }
  .cap:first-child {
    background: var(--rh);
    border-color: color-mix(in srgb, var(--rh) 60%, black);
  }
  .cap.shift {
    background: var(--key-black-top);
    color: #eef1f8;
  }
  .cap.shift:first-child {
    background: var(--lh);
    color: #160826;
  }
  .none {
    font-size: var(--fs-xs);
    color: var(--faint);
    text-align: right;
  }
</style>
