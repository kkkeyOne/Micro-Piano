<script lang="ts">
  import { app } from '../state.svelte'
  import { api, on, pickFolder, pickMidiFile } from '../api'
  import { t } from '../i18n.svelte'
  import type { LibEntry } from '../types'
  import Icon from '../ui/Icon.svelte'

  let { current, onpick, entries = $bindable([]) }: { current: string | null; onpick: (path: string) => void; entries?: LibEntry[] } = $props()

  let query = $state('')
  let loading = $state(false)
  let collapsed = $state<Record<string, boolean>>({})
  /** show only the favourites (remembered on this computer) */
  let favOnly = $state(readFavOnly())

  function readFavOnly(): boolean {
    try {
      return localStorage.getItem('mp.favOnly') === '1'
    } catch {
      return false
    }
  }
  function setFavOnly(v: boolean) {
    favOnly = v
    try {
      localStorage.setItem('mp.favOnly', v ? '1' : '0')
    } catch {
      /* not remembered */
    }
  }

  const favs = $derived(new Set(app.config.favorites ?? []))
  function toggleFav(path: string) {
    app.toggleFavorite(path)
  }

  // the backend watches the library folders: files dropped in appear by themselves
  let rescanTimer: number | undefined
  function rescanSoon(ms = 300) {
    clearTimeout(rescanTimer)
    rescanTimer = window.setTimeout(rescan, ms)
  }
  $effect(() => {
    let off: (() => void) | undefined
    let gone = false
    on('library-changed', () => rescanSoon()).then((f) => (gone ? f() : (off = f)))
    return () => {
      gone = true
      off?.()
      clearTimeout(rescanTimer)
    }
  })
  // a song starred from outside the folders (opened as a single file) joins the list;
  // once per change of the favourites, so a deleted file can't cause endless rescans
  let favKey = ''
  $effect(() => {
    const list = app.config.favorites ?? []
    const key = list.join('|')
    if (key === favKey || loading || !entries.length) return
    favKey = key
    if (list.some((p) => !entries.some((e) => e.path === p))) rescanSoon(150)
  })

  export async function rescan() {
    loading = true
    try {
      entries = await api.scanLibrary()
    } catch (e) {
      app.notify(t('lib.read_err', { err: String(e) }), 'error')
    } finally {
      loading = false
    }
  }

  const FAV = '\u0000fav'
  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase()
    const order = app.config.favorites ?? []
    const fav: LibEntry[] = []
    const map = new Map<string, LibEntry[]>()
    for (const e of entries) {
      if (q && !e.name.toLowerCase().includes(q)) continue
      // a starred song moves up into "Favourites" (not shown twice)
      if (favs.has(e.path)) {
        fav.push(e)
        continue
      }
      if (favOnly) continue
      if (!map.has(e.folder)) map.set(e.folder, [])
      map.get(e.folder)!.push(e)
    }
    fav.sort((a, b) => order.indexOf(a.path) - order.indexOf(b.path))
    const out: [string, LibEntry[]][] = []
    if (fav.length) out.push([FAV, fav])
    return [...out, ...map.entries()]
  })
  const favTotal = $derived(entries.filter((e) => favs.has(e.path)).length)

  function level(nps: number): number {
    return nps < 4 ? 1 : nps < 7 ? 2 : nps < 10 ? 3 : nps < 14 ? 4 : 5
  }
  function fmt(s: number) {
    const m = Math.floor(s / 60)
    return `${m}:${String(Math.floor(s % 60)).padStart(2, '0')}`
  }
  async function addFolder() {
    const f = await pickFolder(t('app.pick_folder'))
    if (!f) return
    app.update((x) => {
      if (!x.library_dirs.includes(f)) x.library_dirs.push(f)
    })
    setTimeout(rescan, 250)
  }
  async function openFile() {
    const f = await pickMidiFile(t('app.pick_midi'))
    if (f) onpick(f)
  }
  function folderLabel(folder: string): string {
    if (folder === FAV) return t('lib.fav_group')
    if (folder === '__demo__') return t('lib.demo_folder')
    if (folder === 'Другие файлы') return t('lib.other_folder')
    return folder
  }
</script>

<aside class="lib">
  <div class="top">
    <div class="search">
      <Icon name="search" size={15} />
      <input id="lib-search" placeholder={t('lib.search')} bind:value={query} />
    </div>
    <button
      type="button"
      class="ib fav-filter"
      class:on={favOnly}
      aria-pressed={favOnly}
      title={favOnly ? t('lib.fav_show_all') : t('lib.fav_only')}
      aria-label={t('lib.fav_only')}
      onclick={() => setFavOnly(!favOnly)}><Icon name={favOnly ? 'starfill' : 'star'} size={16} /></button
    >
    <button type="button" class="ib" title={t('lib.open_file')} aria-label={t('lib.open_file_aria')} onclick={openFile}><Icon name="file" size={16} /></button>
    <button type="button" class="ib" title={t('lib.add_folder')} aria-label={t('lib.add_folder_aria')} onclick={addFolder}><Icon name="plus" size={16} /></button>
  </div>
  <div class="list">
    {#if loading && !entries.length}
      <p class="empty">{t('lib.loading')}</p>
    {:else if !entries.length}
      <div class="empty">
        <p>{t('lib.empty')}</p>
        <button type="button" class="cta" onclick={addFolder}><Icon name="folder" size={15} /> {t('lib.choose_folder')}</button>
      </div>
    {:else if favOnly && !favTotal}
      <div class="empty">
        <p class="estar"><Icon name="star" size={22} /></p>
        <p>{t('lib.no_favs')}</p>
        <button type="button" class="link" onclick={() => setFavOnly(false)}>{t('lib.fav_show_all')}</button>
      </div>
    {:else if !groups.length && query.trim()}
      <p class="empty">{t('lib.nothing')}</p>
    {/if}
    {#each groups as [folder, items] (folder)}
      <button type="button" class="folder" class:favs={folder === FAV} onclick={() => (collapsed[folder] = !collapsed[folder])} aria-expanded={!collapsed[folder]}>
        <span class="fc" class:open={!collapsed[folder]}><Icon name="chevron" size={12} stroke={2.4} /></span>
        {#if folder === FAV}<span class="fstar"><Icon name="starfill" size={11} /></span>{/if}
        <span class="fname">{folderLabel(folder)}</span>
        <span class="count num">{items.length}</span>
      </button>
      {#if !collapsed[folder]}
        {#each items as e (e.path + e.name)}
          {@const fav = favs.has(e.path)}
          <div class="row" class:fav>
            <button type="button" class="song" class:cur={current === e.path} class:bad={!e.ok} disabled={!e.ok} onclick={() => onpick(e.path)} title={e.name}>
              <span class="sname">{e.name}</span>
              <span class="meta">
                <span class="dots" title={t('lib.diff_title', { nps: e.nps.toFixed(1) })}>
                  {#each [1, 2, 3, 4, 5] as d (d)}<i class:on={level(e.nps) >= d}></i>{/each}
                </span>
                <span class="dur mono">{e.ok ? fmt(e.duration) : t('lib.error')}</span>
              </span>
            </button>
            <button
              type="button"
              class="star"
              class:on={fav}
              aria-pressed={fav}
              aria-label={fav ? t('learn.fav_rm_title') : t('learn.fav_add_title')}
              title={fav ? t('learn.fav_rm_title') : t('learn.fav_add')}
              onclick={() => toggleFav(e.path)}><Icon name={fav ? 'starfill' : 'star'} size={15} /></button
            >
          </div>
        {/each}
      {/if}
    {/each}
  </div>
</aside>

<style>
  .lib {
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    background: var(--bg);
    border-right: 1px solid var(--line);
  }
  .top {
    display: flex;
    gap: 6px;
    padding: 12px 12px 8px;
  }
  .search {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 10px;
    border-radius: 9px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--faint);
    min-width: 0;
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    outline: none;
    padding: 7px 0;
    font-size: var(--fs-sm);
    color: var(--text);
  }
  .ib {
    display: grid;
    place-items: center;
    width: 32px;
    border-radius: 9px;
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--muted);
  }
  .ib:hover {
    color: var(--text);
    border-color: var(--line-strong);
  }
  .list {
    flex: 1;
    overflow-y: auto;
    padding: 0 8px 12px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    border: 0;
    background: none;
    padding: 12px 6px 6px;
    color: var(--faint);
    font-family: var(--font-display);
    font-size: 10.5px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    text-align: left;
  }
  .fc {
    display: inline-grid;
    transition: transform 0.15s var(--ease);
  }
  .fc.open {
    transform: rotate(90deg);
  }
  .fname {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-family: var(--font-mono);
    letter-spacing: 0;
  }
  .row {
    position: relative;
  }
  /* the star sits on the title line; the title leaves room for it */
  .star {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border: 0;
    border-radius: 7px;
    background: none;
    color: var(--faint);
    opacity: 0;
    transform: scale(0.85);
    transition:
      opacity 0.12s var(--ease),
      transform 0.12s var(--ease),
      color 0.12s,
      background 0.12s;
  }
  .row:hover .star,
  .row:focus-within .star,
  .star.on {
    opacity: 1;
    transform: none;
  }
  .star:hover {
    background: var(--surface-3);
    color: var(--warn);
  }
  .star.on {
    color: var(--warn);
  }
  .star:active {
    transform: scale(0.85);
  }
  .row .sname {
    padding-right: 24px;
  }
  .folder.favs {
    color: var(--warn);
  }
  .fstar {
    display: inline-grid;
  }
  .fav-filter.on {
    color: var(--warn);
    border-color: color-mix(in srgb, var(--warn) 55%, var(--line));
    background: color-mix(in srgb, var(--warn) 12%, var(--surface-2));
  }
  .estar {
    color: var(--warn);
    margin: 0 0 6px;
  }
  .link {
    border: 0;
    background: none;
    color: var(--accent);
    font-size: var(--fs-sm);
    padding: 4px;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .song {
    display: flex;
    flex-direction: column;
    gap: 3px;
    width: 100%;
    text-align: left;
    border: 0;
    background: none;
    padding: 7px 10px;
    border-radius: 9px;
    border-left: 2px solid transparent;
  }
  .song:hover {
    background: var(--surface-2);
  }
  .song.cur {
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-2));
    border-left-color: var(--accent);
  }
  .song.bad {
    opacity: 0.45;
    cursor: default;
  }
  .sname {
    font-size: var(--fs-sm);
    font-weight: 540;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .dots {
    display: flex;
    gap: 3px;
  }
  .dots i {
    width: 10px;
    height: 3px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  .dots i.on {
    background: var(--lh);
  }
  .dur {
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .empty {
    padding: 24px 10px;
    color: var(--muted);
    font-size: var(--fs-sm);
    text-align: center;
  }
  .cta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    border: 0;
    background: var(--accent);
    color: var(--accent-ink);
    font-weight: 650;
    padding: 8px 14px;
    border-radius: 9px;
  }
</style>
