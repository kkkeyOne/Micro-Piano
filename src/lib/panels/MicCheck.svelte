<script lang="ts">
  import { app } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { noteName } from '../render/keyboard'
  import Icon from '../ui/Icon.svelte'

  // -90..-10 dBFS (a synth on a cable at low volume sits far below a microphone)
  const lvl = $derived(Math.max(0, Math.min(1, (app.level + 90) / 80)))
  const db = $derived(Math.round(app.level))
  const verdict = $derived.by(() => {
    if (!app.status?.mic) return { t: t('mic.check_none'), k: 'bad' }
    if (app.clip) return { t: t('mic.check_clip'), k: 'bad' }
    if (app.level < -75) return { t: t('mic.check_idle'), k: 'idle' }
    return { t: t('mic.check_ok'), k: 'ok' }
  })
</script>

<div class="check">
  <div class="top">
    <span class="mi" class:dead={!app.status?.mic}><Icon name="mic" size={16} /></span>
    <span class="dev" title={app.status?.mic ?? ''}>{app.status?.mic ?? t('mic.check_no_input')}</span>
    <span class="note mono" title={t('mic.check_last_note')}>{app.lastNote !== null ? noteName(app.lastNote) : '—'}</span>
  </div>
  <div class="meter" class:clip={app.clip} aria-label={t('mic.check_level_aria', { db })}>
    <i style="width:{lvl * 100}%"></i>
  </div>
  <div class="foot">
    <span class="v {verdict.k}">{verdict.t}</span>
    <span class="mono db">{db} {t('common.db')}</span>
  </div>
</div>

<style>
  .check {
    padding: 12px 14px;
    border-radius: 12px;
    border: 1px solid var(--line);
    background: var(--surface);
    margin-bottom: 12px;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-bottom: 10px;
  }
  .mi {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 9px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    color: var(--accent);
  }
  .mi.dead {
    background: color-mix(in srgb, var(--wrong) 14%, transparent);
    color: var(--wrong);
  }
  .dev {
    flex: 1;
    min-width: 0;
    font-size: var(--fs-sm);
    font-weight: 560;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .note {
    font-size: 20px;
    font-weight: 700;
    color: var(--accent);
    min-width: 44px;
    text-align: right;
  }
  .meter {
    height: 8px;
    border-radius: 6px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .meter i {
    display: block;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
    transition: width 0.06s linear;
  }
  .meter.clip i {
    background: var(--wrong);
  }
  .foot {
    display: flex;
    justify-content: space-between;
    gap: 10px;
    margin-top: 7px;
    font-size: var(--fs-xs);
  }
  .v.ok {
    color: var(--good);
  }
  .v.bad {
    color: var(--wrong);
  }
  .v.idle,
  .db {
    color: var(--faint);
  }
</style>
