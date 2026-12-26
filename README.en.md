<div align="center">

<img src="src-tauri/icons/128x128@2x.png" alt="Micro-Piano" width="96" />

# Micro-Piano

**A desktop app for learning piano and synthesizer with falling notes and real-time audio pitch recognition**

[![Release](https://img.shields.io/github/v/release/kkkeyOne/Micro-Piano?style=flat-square&color=38bdf8)](https://github.com/kkkeyOne/Micro-Piano/releases/latest)
[![Platform](https://img.shields.io/badge/Windows_10-x64-0078D6?style=flat-square&logo=windows)](https://github.com/kkkeyOne/Micro-Piano/releases/latest)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue?style=flat-square)](LICENSE)

[Русский](README.md) · **English**

<br />

<p align="center">
  <img src="docs/preview-trail.jpg" alt="Micro-Piano — Trail style & QWERTY layout" width="400" />
  &nbsp;
  <img src="docs/preview-neon.jpg" alt="Micro-Piano — Neon style & musical note labels" width="400" />
</p>

</div>

---

**Micro-Piano** helps you learn songs on an acoustic piano, synthesizer, or PC keyboard using falling notes. It listens through a **regular microphone** — no USB-MIDI cable required — and also supports MIDI keyboards and PC keyboard play.

> [!NOTE]
> **OS Support:** this release has been tested on **Windows 10 (64-bit)** only. Support for Windows 11 and potentially Linux is planned for future releases.

> [!IMPORTANT]
> **About microphone recognition:**
> - **Instrument calibration is strongly recommended** before playing via microphone (*Settings → My Instruments → Start calibration*). It takes a couple of minutes and significantly improves accuracy.
> - Microphone pitch detection is **not perfect yet**: chord mistakes and occasional extra notes can happen, and accuracy heavily depends on the sound quality of your instrument, room acoustics, and microphone. Detection is still actively being tested and improved.

## Features

- **Falling-notes learning** — **Wait** mode (pauses until you play the right chord), **Free play**, and **Listen**. Practice left/right hands separately, adjust tempo on the fly (`F4` / `F5`), start immediately with built-in demo songs, or load your own `.mid` / `.midi` files.
- **Wireless microphone recognition** — real-time polyphonic pitch detection with per-instrument calibration profiles and a voice/noise filter.
- **PC keyboard & MIDI support** — practice without an instrument (including `Shift` for black keys) or plug in any MIDI keyboard.
- **Send notes to other apps** — **QWERTY** key mapping (61/88-key Virtual Piano layout, toggle with `F8`) and virtual **MIDI output** (for DAWs and other music software).
- **Audio routing to other apps** — send the built-in piano, live instrument monitor, and optionally your voice microphone to a virtual audio cable (such as VB-CABLE).
- **Built-in grand piano & visuals** — Salamander Grand Piano V3 samples, dark themes (`Night` / `OLED`), customizable note styles (`Neon`, `Trail`, `Simple`), and English/Russian UI.

## Download & Install

1. Go to **[Releases](https://github.com/kkkeyOne/Micro-Piano/releases/latest)** and download **`Micro-Piano_0.1.0_x64-setup.exe`**.
2. Run the installer — no administrator rights required; piano samples and built-in demo MIDI tracks are already bundled.

> [!WARNING]
> **Windows SmartScreen & safety**
> - The installer is not currently code-signed, so Windows SmartScreen may show *"Windows protected your PC"* on first launch. Click **More info → Run anyway**.
> - Download Micro-Piano only from this official GitHub repository.
> - If you use keyboard output (QWERTY / auto-play) with third-party games, make sure it complies with that game's rules.

## Quick Start

1. Launch **Micro-Piano** and open the **Learn** tab — the built-in **Demo** group includes two public-domain classical pieces ready for listening and practice.
2. If you play an acoustic piano or synthesizer via **microphone**, open **Settings → My Instruments → Start calibration** first.
3. Choose your input (**Microphone**, **MIDI**, or **PC keyboard**) and mode (**Wait**, **Free play**, or **Listen**).
4. Click **`+`** in the song library to add your own folder of `.mid` / `.midi` files.

## FAQ

<details>
<summary><b>The microphone detects extra notes or echo — how can I fix it?</b></summary>

- Run instrument calibration in the same room with the same microphone placement.
- Turn off reverb/chorus effects on your synthesizer and use headphones for PC audio so the mic doesn't hear playback twice.
- In **Settings → Microphone**, enable the **Voice & noise filter**, lower sensitivity if needed, and narrow the note range to match your keyboard.

</details>

<details>
<summary><b>How do I route piano audio to a voice call or another app?</b></summary>

1. Install a virtual audio cable (e.g. [VB-CABLE](https://vb-audio.com/Cable/)).
2. In **Settings → Microphone → Audio to other apps**, choose `CABLE Input` (and optionally mix in your voice microphone).
3. Select `CABLE Output` as your microphone in the target app.

</details>

<details>
<summary><b>Default hotkeys</b></summary>

| Key | Action |
| :---: | :--- |
| `F3` | Play / Pause in Learn |
| `F4` / `F5` | Speed −5% / +5% |
| `F8` | Toggle sending to game |

All hotkeys can be customized in **Settings → Binds**.

</details>

## Building from Source

Requires **Rust** (MSVC), **Node.js 20+**, and **WebView2** (preinstalled on Windows 10/11).

```powershell
git clone https://github.com/kkkeyOne/Micro-Piano.git
cd Micro-Piano
npm install
bash tools/fetch_samples.sh   # Salamander Grand Piano V3 samples (CC-BY 3.0)
npx tauri dev                 # run in development mode
npx tauri build               # build MicroPiano.exe and NSIS installer
```

## License & Credits

- Source code is licensed under **[GNU GPL v3.0](LICENSE)** — free and open-source, requiring derivative distributions to stay open-source and preserve attribution.
- Built-in piano samples: **Salamander Grand Piano V3** by Alexander Holm, licensed under [CC-BY 3.0](https://creativecommons.org/licenses/by/3.0/).
- Built-in demo MIDI files: public-domain classical pieces (J. S. Bach, L. van Beethoven).
