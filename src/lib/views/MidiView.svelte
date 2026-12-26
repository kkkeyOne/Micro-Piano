<script lang="ts">
  import { onMount } from 'svelte'
  import { app, onNote } from '../state.svelte'
  import { t } from '../i18n.svelte'
  import { noteName } from '../render/keyboard'
  import type { NoteEvent } from '../types'
  import LiveStage from './LiveStage.svelte'

  const c = $derived(app.config.midi)
  let log = $state<{ id: number; note: number; vel: number; t: number }[]>([])
  let lastVel = $state(0)
  let id = 0

  onMount(() =>
    onNote((e: NoteEvent) => {
      if (!e.on || (e.src !== c.source && e.src !== 'ui')) return
      lastVel = c.velocity === 'fixed' ? c.fixed_velocity : e.vel
      log = [{ id: id++, note: e.note + c.transpose, vel: lastVel, t: e.t }, ...log].slice(0, 12)
    }),
  )
  const range = $derived<[number, number]>([Math.max(21, app.config.detector.note_lo), Math.min(108, app.config.detector.note_hi)])
</script>

<LiveStage source={c.source} lo={range[0]} hi={range[1]}>
  {#snippet left()}
    <div class="panel">
      <div class="eyebrow">{c.source === 'mic' ? t('midi.mic_title') : t('midi.midi_title')}</div>
      <div class="port">
        <span class="led" class:ok={!!app.status?.midi_out} class:err={!!app.status?.midi_out_error}></span>
        <div class="pt">
          <div class="pn">{app.status?.midi_out ?? (c.out_port ? t('midi.port_unavail') : t('midi.port_none'))}</div>
          <div class="ps">
            {#if app.status?.midi_out_error}{app.status.midi_out_error}
            {:else if app.status?.midi_out}{t('midi.port_ok', { ch: c.channel + 1 })}
            {:else}{t('midi.port_pick')}{/if}
          </div>
        </div>
      </div>
      <div class="vel">
        <span class="vl">{t('midi.last_vel')}</span>
        <div class="vbar"><i style="width:{(lastVel / 127) * 100}%"></i></div>
        <span class="vv mono">{lastVel}</span>
      </div>
      <p class="hint">{t('midi.view_hint')}</p>
    </div>
  {/snippet}
  {#snippet right()}
    <div class="mon">
      <div class="eyebrow r">{t('midi.monitor')}</div>
      <table>
        <tbody>
          {#each log as l (l.id)}
            <tr>
              <td class="mono nn">{noteName(l.note)}</td>
              <td class="mono">#{l.note}</td>
              <td class="bar"><i style="width:{(l.vel / 127) * 100}%"></i></td>
              <td class="mono v">{l.vel}</td>
            </tr>
          {:else}
            <tr><td class="none" colspan="4">{t('midi.quiet')}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/snippet}
</LiveStage>

<style>
  .panel,
  .mon {
    width: 320px;
    padding: 16px 18px;
    border-radius: 16px;
    background: color-mix(in srgb, var(--surface) 86%, transparent);
    border: 1px solid var(--line-strong);
    backdrop-filter: blur(10px);
  }
  .mon {
    width: 260px;
  }
  .eyebrow {
    font-family: var(--font-display);
    font-size: 10.5px;
    letter-spacing: 0.1em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .port {
    display: flex;
    gap: 12px;
    align-items: center;
    margin: 12px 0;
    padding: 12px;
    border-radius: 12px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .led {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--faint);
    flex: none;
  }
  .led.ok {
    background: var(--good);
    box-shadow: 0 0 12px var(--good);
  }
  .led.err {
    background: var(--wrong);
  }
  .pn {
    font-weight: 650;
  }
  .ps {
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .vel {
    display: grid;
    grid-template-columns: 1fr 34px;
    gap: 6px 10px;
    align-items: center;
  }
  .vl {
    grid-column: 1 / -1;
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .vbar,
  .bar {
    height: 6px;
    border-radius: 6px;
    background: var(--surface-3);
    overflow: hidden;
  }
  .vbar i,
  .bar i {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, var(--rh), var(--lh));
    border-radius: inherit;
  }
  .vv {
    text-align: right;
    font-weight: 700;
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.5;
    margin: 12px 0 0;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    margin-top: 8px;
  }
  td {
    padding: 4px 4px;
    font-size: var(--fs-sm);
  }
  td.nn {
    font-weight: 700;
    color: var(--accent);
  }
  td.bar {
    width: 40%;
  }
  td.v {
    text-align: right;
    color: var(--muted);
  }
  .none {
    color: var(--faint);
    font-size: var(--fs-xs);
    text-align: right;
  }
</style>
