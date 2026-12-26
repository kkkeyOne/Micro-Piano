pub mod audio;
pub mod calib;
pub mod config;
pub mod dsp;
pub mod engine;
pub mod hotkeys;
pub mod keys;
pub mod midi;
pub mod notes;
pub mod profiles;
pub mod storage;

use serde::Serialize;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

use audio::synth::SynthCmd;
use calib::{CalibAction, CalibSpec};
use config::Config;
use engine::{Engine, Status};
use midi::file::Song;
use midi::library::LibEntry;
use profiles::Profile;

type Eng<'a> = State<'a, Arc<Engine>>;

#[derive(Serialize)]
struct Devices {
    audio_inputs: Vec<String>,
    audio_outputs: Vec<String>,
    default_input: Option<String>,
    midi_inputs: Vec<String>,
    midi_outputs: Vec<String>,
}

#[derive(Serialize)]
struct Bootstrap {
    config: Config,
    devices: Devices,
    profiles: Vec<Profile>,
    status: Status,
    labels61: Vec<Option<String>>,
    labels88: Vec<Option<String>>,
    version: String,
}

fn devices_now() -> Devices {
    Devices {
        audio_inputs: audio::input::list_inputs(),
        audio_outputs: audio::output::list_outputs(),
        default_input: audio::input::default_input_name(),
        midi_inputs: midi::ports::list_inputs(),
        midi_outputs: midi::ports::list_outputs(),
    }
}

#[tauri::command]
async fn bootstrap(e: Eng<'_>) -> Result<Bootstrap, String> {
    Ok(Bootstrap {
        config: (*e.config()).clone(),
        devices: devices_now(),
        profiles: e.profiles.lock().list.clone(),
        status: e.status.lock().clone(),
        labels61: keys::layout::labels("roblox61"),
        labels88: keys::layout::labels("roblox88"),
        version: env!("CARGO_PKG_VERSION").into(),
    })
}

#[tauri::command]
async fn devices() -> Result<Devices, String> {
    Ok(devices_now())
}

#[tauri::command]
async fn set_config(app: tauri::AppHandle, e: Eng<'_>, config: Config) -> Result<Config, String> {
    let old = e.config();
    let new = e.set_config(config);
    if hotkeys::changed(&old, &new) {
        hotkeys::apply(&app, &new);
    }
    Ok((*new).clone())
}

/// While the settings page waits for a new key, global hotkeys are released.
#[tauri::command]
fn hotkeys_suspend(app: tauri::AppHandle, on: bool) {
    hotkeys::suspend(&app, on);
}

/// Trigger a hotkey action from the focused WebView2 window (Windows WH_KEYBOARD_LL
/// can be bypassed by Chromium when WebView2 itself owns keyboard focus).
#[tauri::command]
fn trigger_hotkey(e: Eng<'_>, id: String) {
    e.trigger_hotkey(&id);
}

fn data_dirs(app: &tauri::AppHandle) -> (std::path::PathBuf, std::path::PathBuf) {
    let data = app.path().app_config_dir().unwrap_or_else(|_| ".".into());
    let web = app.path().app_local_data_dir().map(|p| p.join("EBWebView")).unwrap_or_else(|_| ".".into());
    (data, web)
}

#[tauri::command]
async fn storage_info(app: tauri::AppHandle, e: Eng<'_>) -> Result<storage::StorageInfo, String> {
    let (data, web) = data_dirs(&app);
    let lib = e.config().library_dirs.clone();
    tauri::async_runtime::spawn_blocking(move || storage::info(&data, &web, &lib)).await.map_err(|x| x.to_string())
}

#[tauri::command]
async fn storage_delete_recordings(app: tauri::AppHandle, e: Eng<'_>) -> Result<storage::StorageInfo, String> {
    let (data, web) = data_dirs(&app);
    let lib = e.config().library_dirs.clone();
    tauri::async_runtime::spawn_blocking(move || {
        storage::delete_recordings(&data).map_err(|x| x.to_string())?;
        Ok(storage::info(&data, &web, &lib))
    })
    .await
    .map_err(|x| x.to_string())?
}

/// Open one of the app's folders (or a MIDI library folder) in Explorer.
#[tauri::command]
fn open_folder(app: tauri::AppHandle, e: Eng<'_>, which: String, path: Option<String>) -> Result<(), String> {
    let (data, web) = data_dirs(&app);
    let p = match which.as_str() {
        "data" => data,
        "webview" => web,
        "library" => {
            let p = path.ok_or("нет пути")?;
            // only folders the user added to the library
            if !e.config().library_dirs.contains(&p) {
                return Err("неизвестная папка".into());
            }
            std::path::PathBuf::from(p)
        }
        _ => return Err("неизвестная папка".into()),
    };
    storage::open_in_explorer(&p)
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    storage::open_url(&url)
}

fn demo_dir(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    if let Ok(r) = app.path().resource_dir() {
        for c in [r.join("resources").join("demo"), r.join("demo")] {
            if c.is_dir() {
                return Some(c);
            }
        }
    }
    let dev = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("demo");
    dev.is_dir().then_some(dev)
}

#[tauri::command]
async fn scan_library(app: tauri::AppHandle, e: Eng<'_>) -> Result<Vec<LibEntry>, String> {
    let cfg = e.config();
    let (dirs, favs) = (cfg.library_dirs.clone(), cfg.favorites.clone());
    let demo = demo_dir(&app);
    tauri::async_runtime::spawn_blocking(move || midi::library::scan_with_demo(&dirs, &favs, demo.as_deref()))
        .await
        .map_err(|x| x.to_string())
}

#[tauri::command]
async fn load_song(path: String) -> Result<Song, String> {
    tauri::async_runtime::spawn_blocking(move || midi::file::load_song(std::path::Path::new(&path)).map_err(|x| x.to_string()))
        .await
        .map_err(|x| x.to_string())?
}

/// Copy a dropped MIDI file into the first library folder; returns the copy's path.
#[tauri::command]
fn import_midi(e: Eng<'_>, path: String) -> Result<String, String> {
    let src = std::path::PathBuf::from(&path);
    let ext = src.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext != "mid" && ext != "midi" {
        return Err("это не MIDI-файл".into());
    }
    let dir = e.config().library_dirs.first().cloned().ok_or("сначала добавь папку с MIDI в настройках")?;
    let dir = std::path::PathBuf::from(dir);
    // already inside the library: nothing to copy
    if src.starts_with(&dir) {
        return Ok(path);
    }
    std::fs::create_dir_all(&dir).map_err(|x| x.to_string())?;
    let stem = src.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "song".into());
    let mut dst = dir.join(src.file_name().ok_or("нет имени файла")?);
    let mut i = 2;
    while dst.exists() {
        dst = dir.join(format!("{stem} ({i}).{ext}"));
        i += 1;
    }
    std::fs::copy(&src, &dst).map_err(|x| x.to_string())?;
    Ok(dst.to_string_lossy().to_string())
}

#[tauri::command]
fn ui_note(e: Eng<'_>, on: bool, note: u8, vel: u8) {
    e.send_ui_note(on, note, vel);
}

#[tauri::command]
fn synth_note(e: Eng<'_>, on: bool, note: u8, vel: u8) {
    e.synth(if on { SynthCmd::On { note, vel } } else { SynthCmd::Off { note } });
}

#[tauri::command]
fn auto_note(e: Eng<'_>, on: bool, note: u8, vel: u8) {
    e.auto_note(on, note, vel);
}

#[tauri::command]
fn auto_all_off(e: Eng<'_>) {
    e.auto_all_off();
}

#[tauri::command]
fn synth_all_off(e: Eng<'_>) {
    e.synth(SynthCmd::AllOff);
}

#[tauri::command]
fn synth_sustain(e: Eng<'_>, on: bool) {
    e.synth(SynthCmd::Sustain(on));
}

#[tauri::command]
fn synth_click(e: Eng<'_>, hz: f32, gain: f32) {
    e.synth(SynthCmd::Click { hz, gain });
}

#[tauri::command]
fn toggle_qwerty(e: Eng<'_>) -> bool {
    e.toggle_qwerty()
}

#[tauri::command]
fn calib_start(e: Eng<'_>, spec: CalibSpec) -> Result<(), String> {
    e.calib_start(spec)
}

#[tauri::command]
fn calib_action(e: Eng<'_>, action: CalibAction) {
    e.calib_action(action);
}

#[tauri::command]
async fn calib_save(e: Eng<'_>, name: String) -> Result<Profile, String> {
    let eng = e.inner().clone();
    tauri::async_runtime::spawn_blocking(move || eng.calib_save(name)).await.map_err(|x| x.to_string())?
}

#[tauri::command]
fn profiles_list(e: Eng<'_>) -> Vec<Profile> {
    e.profiles.lock().list.clone()
}

#[tauri::command]
fn profile_rename(e: Eng<'_>, id: String, name: String) -> Result<Vec<Profile>, String> {
    let mut store = e.profiles.lock();
    store.rename(&id, &name).map_err(|x| x.to_string())?;
    let list = store.list.clone();
    drop(store);
    if e.config().active_profile == id {
        e.apply_profile(&id);
    }
    Ok(list)
}

#[tauri::command]
fn profile_delete(e: Eng<'_>, id: String) -> Vec<Profile> {
    e.profiles.lock().delete(&id);
    if e.config().active_profile == id {
        let mut c = (*e.config()).clone();
        c.active_profile = "default".into();
        let cfg = e.set_config(c);
        let _ = e.app.emit("config", (*cfg).clone());
    }
    e.profiles.lock().list.clone()
}

#[tauri::command]
fn status(e: Eng<'_>) -> Status {
    e.status.lock().clone()
}

#[tauri::command]
fn layout_labels(layout: String) -> Vec<Option<String>> {
    keys::layout::labels(&layout)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let engine = Engine::start(app.handle().clone());
            app.manage(engine.clone());
            engine.apply_always_on_top();
            hotkeys::apply(app.handle(), &engine.config());
            // MIDI files dropped into a library folder show up without a restart
            let watch_app = app.handle().clone();
            let watch_eng = engine.clone();
            std::thread::Builder::new()
                .name("library-watch".into())
                .spawn(move || {
                    let mut last: Option<u64> = None;
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(2000));
                        let dirs = watch_eng.config().library_dirs.clone();
                        let sig = midi::library::signature(&dirs);
                        if last.is_some_and(|l| l != sig) {
                            let _ = watch_app.emit("library-changed", ());
                        }
                        last = Some(sig);
                    }
                })
                .ok();
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            devices,
            set_config,
            scan_library,
            load_song,
            ui_note,
            synth_note,
            auto_note,
            auto_all_off,
            synth_all_off,
            synth_sustain,
            synth_click,
            toggle_qwerty,
            calib_start,
            calib_action,
            calib_save,
            profiles_list,
            profile_rename,
            profile_delete,
            status,
            layout_labels,
            hotkeys_suspend,
            trigger_hotkey,
            storage_info,
            storage_delete_recordings,
            open_folder,
            open_url,
            import_midi
        ])
        .run(tauri::generate_context!())
        .expect("error while running Micro-Piano");
}
