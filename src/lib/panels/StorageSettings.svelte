<script lang="ts">
  import { onMount } from 'svelte'
  import { app } from '../state.svelte'
  import { api } from '../api'
  import { formatBytes, pluralWord, t } from '../i18n.svelte'
  import type { StorageInfo } from '../types'
  import Icon from '../ui/Icon.svelte'

  let info = $state<StorageInfo | null>(null)
  let failed = $state<string | null>(null)
  let confirmRec = $state(false)
  let busy = $state(false)

  async function load() {
    try {
      info = await api.storageInfo()
      failed = null
    } catch (e) {
      failed = String(e)
    }
  }
  onMount(load)

  async function deleteRecordings() {
    busy = true
    try {
      info = await api.storageDeleteRecordings()
      app.notify(t('stor.recordings_deleted'), 'good')
    } catch (e) {
      app.notify(String(e), 'error')
    } finally {
      busy = false
      confirmRec = false
    }
  }
  async function open(which: 'data' | 'webview' | 'library', path?: string) {
    try {
      await api.openFolder(which, path)
    } catch (e) {
      app.notify(String(e), 'error')
    }
  }

  const appTotal = $derived(info ? info.settings_bytes + info.presets_bytes + info.recordings_bytes + info.webview_bytes : 0)
  const midiTotal = $derived(info ? info.library.reduce((s, d) => s + d.bytes, 0) : 0)
  const parts = $derived(
    info
      ? [
          { k: 'set', b: info.settings_bytes, c: 'var(--muted)' },
          { k: 'pre', b: info.presets_bytes, c: 'var(--rh)' },
          { k: 'rec', b: info.recordings_bytes, c: 'var(--lh)' },
          { k: 'web', b: info.webview_bytes, c: 'var(--faint)' },
        ]
      : [],
  )
</script>

{#if failed}
  <p class="err">{t('stor.fail', { err: failed })}</p>
{:else if !info}
  <p class="loading">{t('stor.loading')}</p>
{:else}
  <div class="total">
    <div>
      <div class="big mono">{formatBytes(appTotal)}</div>
      <div class="sub">{t('stor.sub')}</div>
    </div>
    <button type="button" class="ghost" onclick={load} title={t('stor.recalc')}><Icon name="restart" size={15} /></button>
  </div>
  <div class="bar" aria-hidden="true">
    {#each parts as p (p.k)}
      {#if p.b > 0}<i style="flex:{p.b};background:{p.c}"></i>{/if}
    {/each}
  </div>

  <div class="list">
    <div class="item">
      <span class="dot" style="background:var(--muted)"></span>
      <div class="txt">
        <span class="name">{t('stor.settings')}</span>
        <span class="hint">{t('stor.settings_hint')}</span>
      </div>
      <span class="num mono">{formatBytes(info.settings_bytes)}</span>
      <button type="button" class="btn" onclick={() => open('data')}><Icon name="folder" size={14} /> {t('common.open')}</button>
    </div>

    <div class="item">
      <span class="dot" style="background:var(--rh)"></span>
      <div class="txt">
        <span class="name">{t('stor.presets')}</span>
        <span class="hint">{t('stor.presets_hint', { n: info.presets, word: pluralWord(info.presets, 'preset') })}</span>
      </div>
      <span class="num mono">{formatBytes(info.presets_bytes)}</span>
      <button type="button" class="btn" onclick={() => app.openSettings('instruments')}>{t('common.go_to')}</button>
    </div>

    <div class="item">
      <span class="dot" style="background:var(--lh)"></span>
      <div class="txt">
        <span class="name">{t('stor.recordings')}</span>
        <span class="hint">
          {#if info.recordings}
            {t('stor.recordings_hint', { n: info.recordings, word: pluralWord(info.recordings, 'preset_gen') })}
          {:else}
            {t('stor.recordings_none')}
          {/if}
        </span>
      </div>
      <span class="num mono">{formatBytes(info.recordings_bytes)}</span>
      {#if confirmRec}
        <span class="confirm">
          <button type="button" class="danger" disabled={busy} onclick={deleteRecordings}>{t('common.delete')}</button>
          <button type="button" class="btn" onclick={() => (confirmRec = false)}>{t('common.cancel')}</button>
        </span>
      {:else}
        <button type="button" class="btn" disabled={!info.recordings} onclick={() => (confirmRec = true)}><Icon name="trash" size={14} /> {t('common.delete')}</button>
      {/if}
    </div>
    {#if confirmRec}
      <p class="warn">{t('stor.recordings_warn')}</p>
    {/if}

    <div class="item">
      <span class="dot" style="background:var(--faint)"></span>
      <div class="txt">
        <span class="name">{t('stor.cache')}</span>
        <span class="hint">{t('stor.cache_hint')}</span>
      </div>
      <span class="num mono">{formatBytes(info.webview_bytes)}</span>
      <button type="button" class="btn" onclick={() => open('webview')}><Icon name="folder" size={14} /> {t('common.open')}</button>
    </div>
  </div>

  <div class="gl">{t('stor.midi_dirs')} · {formatBytes(midiTotal)}</div>
  <div class="list">
    {#each info.library as d (d.dir)}
      <div class="item">
        <span class="fi"><Icon name="folder" size={16} /></span>
        <div class="txt">
          <span class="name path mono" title={d.dir}>{d.dir}</span>
          <span class="hint">{d.exists ? `${d.files} ${pluralWord(d.files, 'file')}` : t('stor.dir_missing')}</span>
        </div>
        <span class="num mono">{formatBytes(d.bytes)}</span>
        <button type="button" class="btn" disabled={!d.exists} onclick={() => open('library', d.dir)}><Icon name="folder" size={14} /> {t('common.open')}</button>
      </div>
    {:else}
      <p class="hint pad">{t('stor.no_dirs')}</p>
    {/each}
  </div>
  <p class="note">{t('stor.note')}</p>
{/if}

<style>
  .loading,
  .err {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .err {
    color: var(--wrong);
  }
  .total {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px;
    margin-bottom: 10px;
  }
  .big {
    font-size: 30px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }
  .sub {
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 8px;
    border-radius: 6px;
    overflow: hidden;
    background: var(--surface-3);
    margin-bottom: 14px;
  }
  .bar i {
    display: block;
    min-width: 3px;
  }
  .list {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--surface);
    margin-bottom: 14px;
    overflow: hidden;
  }
  .item {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto auto;
    align-items: center;
    gap: 12px;
    padding: 11px 14px;
  }
  .item + .item,
  .warn + .item {
    border-top: 1px solid var(--line);
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 3px;
  }
  .fi {
    color: var(--muted);
    display: grid;
  }
  .txt {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .name {
    font-size: var(--fs-sm);
    font-weight: 560;
  }
  .path {
    font-size: var(--fs-xs);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .hint {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.35;
  }
  .pad {
    padding: 12px 14px;
    margin: 0;
  }
  .num {
    font-size: var(--fs-sm);
    font-weight: 650;
    white-space: nowrap;
  }
  .btn,
  .danger,
  .ghost {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-xs);
    font-weight: 560;
    border-radius: 8px;
    padding: 6px 10px;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    white-space: nowrap;
  }
  .btn:disabled {
    opacity: 0.4;
  }
  .ghost {
    border-color: transparent;
    background: none;
    color: var(--muted);
    padding: 6px;
  }
  .danger {
    background: var(--wrong);
    border-color: var(--wrong);
    color: #fff;
  }
  .confirm {
    display: inline-flex;
    gap: 6px;
  }
  .warn {
    margin: 0;
    padding: 0 14px 11px 35px;
    font-size: var(--fs-xs);
    color: var(--warn);
    line-height: 1.4;
  }
  .gl {
    font-family: var(--font-display);
    font-size: var(--fs-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--faint);
    padding: 6px 0 8px;
  }
  .note {
    font-size: var(--fs-xs);
    color: var(--faint);
    margin: 0;
  }
  @container (max-width: 520px) {
    .item {
      grid-template-columns: auto minmax(0, 1fr) auto;
    }
    .item > .btn,
    .item > .confirm {
      grid-column: 2 / -1;
      justify-self: start;
    }
  }
</style>
