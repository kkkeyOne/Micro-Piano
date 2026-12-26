<script lang="ts">
  let { name, size = 18, stroke = 1.8 }: { name: string; size?: number; stroke?: number } = $props()

  const P: Record<string, string> = {
    chevron: 'M9 6l6 6-6 6',
    play: 'M8 5.5v13l11-6.5z',
    pause: 'M8 5h3v14H8zM13 5h3v14h-3z',
    restart: 'M4 12a8 8 0 1 0 2.4-5.7M4 4v4.5h4.5',
    mic: 'M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21',
    micoff: 'M12 3a3 3 0 0 0-3 3v6a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM5.5 11a6.5 6.5 0 0 0 13 0M12 17.5V21M4 4l16 16',
    vol: 'M4 9.5h3.5l5-4v13l-5-4H4zM16 9a4.2 4.2 0 0 1 0 6M18.6 6.5a7.8 7.8 0 0 1 0 11',
    voloff: 'M4 9.5h3.5l5-4v13l-5-4H4zM16 9.5l5 5M21 9.5l-5 5',
    sun: 'M12 7.5a4.5 4.5 0 1 0 0 9 4.5 4.5 0 0 0 0-9zM12 2v2M12 20v2M4.2 4.2l1.4 1.4M18.4 18.4l1.4 1.4M2 12h2M20 12h2M4.2 19.8l1.4-1.4M18.4 5.6l1.4-1.4',
    moon: 'M20 14.5A8 8 0 0 1 9.5 4a8 8 0 1 0 10.5 10.5z',
    oled: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 3v18',
    min: 'M6 12h12',
    max: 'M6.5 6.5h11v11h-11z',
    close: 'M6.5 6.5l11 11M17.5 6.5l-11 11',
    folder: 'M3.5 6.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z',
    file: 'M7 3.5h7l4 4V20a.5.5 0 0 1-.5.5h-10A.5.5 0 0 1 7 20zM14 3.5V8h4',
    search: 'M10.5 4a6.5 6.5 0 1 0 0 13 6.5 6.5 0 0 0 0-13zM15.5 15.5L20 20',
    plus: 'M12 5v14M5 12h14',
    trash: 'M5 7h14M10 7V4.5h4V7M7 7l1 13h8l1-13',
    edit: 'M4 20h4L19 9l-4-4L4 16zM13.5 6.5l4 4',
    check: 'M5 12.5l4.5 4.5L19 7',
    x: 'M6 6l12 12M18 6L6 18',
    keyboard: 'M3 7h18v10H3zM6.5 10h1M10 10h1M13.5 10h1M17 10h1M7.5 13.5h9',
    piano: 'M3.5 4.5h17v15h-17zM8 4.5v9M12 4.5v9M16 4.5v9M8 13.5v6M12 13.5v6M16 13.5v6',
    midi: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM7.5 12h.01M16.5 12h.01M9 8.5h.01M15 8.5h.01M12 7h.01M12 16v-2',
    wave: 'M3 12h2l2-6 3 12 3-15 3 15 2-6h3',
    hand: 'M8 13V6.5a1.5 1.5 0 0 1 3 0V12M11 11V5a1.5 1.5 0 0 1 3 0v6M14 11V6.5a1.5 1.5 0 0 1 3 0V14a6 6 0 0 1-6 6h-.5a6 6 0 0 1-5-2.7L3.6 14a1.5 1.5 0 0 1 2.4-1.8L8 14.5',
    target: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 11.5v1',
    speed: 'M5 17a8 8 0 1 1 14 0M12 13l4-4',
    metronome: 'M9 3.5h6l3.5 17h-13zM12 15l5-8M7.5 16h9',
    gear: 'M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM19.4 13.5l1.6 1-2 3.4-1.8-.7a7 7 0 0 1-1.7 1L15.2 20h-4l-.3-1.8a7 7 0 0 1-1.7-1l-1.8.7-2-3.4 1.6-1a7 7 0 0 1 0-2L5.4 10.5l2-3.4 1.8.7a7 7 0 0 1 1.7-1L11.2 5h4l.3 1.8a7 7 0 0 1 1.7 1l1.8-.7 2 3.4-1.6 1a7 7 0 0 1 0 2z',
    back: 'M15 6l-6 6 6 6',
    skip: 'M6 6l8 6-8 6zM17 6v12',
    record: 'M12 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10z',
    bolt: 'M13 3L5 13.5h6L10 21l8-10.5h-6z',
    info: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM12 11v5.5M12 7.5h.01',
    pin: 'M9.5 3.5h5M10.5 3.5l-.5 6-3 3v1.5h10V12.5l-3-3-.5-6M12 14v6.5',
    expand: 'M14 4h6v6M20 4l-6.5 6.5M10 20H4v-6M4 20l6.5-6.5',
    shrink: 'M19.5 4.5L14 10M14 5v5h5M4.5 19.5L10 14M10 19v-5H5',
    storage: 'M4 6.5c0-1.4 3.6-2.5 8-2.5s8 1.1 8 2.5-3.6 2.5-8 2.5-8-1.1-8-2.5zM4 6.5v11c0 1.4 3.6 2.5 8 2.5s8-1.1 8-2.5v-11M4 12c0 1.4 3.6 2.5 8 2.5s8-1.1 8-2.5',
    sparkle: 'M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9zM18.5 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z',
    sliders: 'M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4',
    star: 'M12 3.6l2.55 5.2 5.75.84-4.16 4.05.98 5.72L12 16.7l-5.12 2.7.98-5.72L3.7 9.64l5.75-.84z',
    starfill: 'M12 3.6l2.55 5.2 5.75.84-4.16 4.05.98 5.72L12 16.7l-5.12 2.7.98-5.72L3.7 9.64l5.75-.84z',
    feedback: 'M4 5.5A1.5 1.5 0 0 1 5.5 4h13A1.5 1.5 0 0 1 20 5.5v9A1.5 1.5 0 0 1 18.5 16H9l-4.5 4v-4H5.5A1.5 1.5 0 0 1 4 14.5zM8.5 9h7M8.5 12h4.5',
    ext: 'M8 16L16 8M10 8h6v6',
  }
  const filled = new Set(['play', 'pause', 'record', 'starfill'])
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={filled.has(name) ? 'currentColor' : 'none'}
  stroke={filled.has(name) ? 'none' : 'currentColor'}
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
>
  <path d={P[name] ?? ''} />
</svg>
