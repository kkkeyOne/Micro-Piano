//! Microphone / line-in capture → mono f32 ring buffer.

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::Arc;

use super::monitor::Monitor;

pub struct MicStream {
    _stream: cpal::Stream,
    pub sr: u32,
    pub name: String,
    pub channels: u16,
}

/// Which input channel(s) feed the detector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelMode {
    /// Use the channel that carries the music; mix if both do.
    Auto,
    Mix,
    Left,
    Right,
}

impl ChannelMode {
    pub fn from_setting(s: &str) -> Self {
        match s {
            "mix" => ChannelMode::Mix,
            "left" => ChannelMode::Left,
            "right" => ChannelMode::Right,
            _ => ChannelMode::Auto,
        }
    }
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "Unknown".into())
}

pub fn list_inputs() -> Vec<String> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for d in devs {
            let n = device_name(&d);
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

pub fn default_input_name() -> Option<String> {
    cpal::default_host().default_input_device().map(|d| device_name(&d))
}

fn find_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(name) = name {
        if let Ok(devs) = host.input_devices() {
            for d in devs {
                if device_name(&d) == name {
                    return Some(d);
                }
            }
        }
    }
    host.default_input_device()
}

/// Picks the channel that carries music. A cable that only wires one side (common with
/// headphone cables used as line cables) leaves the other channel with hum or hiss, so
/// "auto" compares the high-passed peak level of both sides.
struct ChannelPicker {
    mode: ChannelMode,
    a: f32,
    decay: f32,
    x_prev: [f32; 2],
    y: [f32; 2],
    env: [f32; 2],
    sel: ChannelMode,
}

impl ChannelPicker {
    fn new(mode: ChannelMode, sr: f32) -> Self {
        ChannelPicker {
            mode,
            a: (-2.0 * std::f32::consts::PI * 300.0 / sr).exp(),
            decay: (-1.0 / (sr * 3.0)).exp(),
            x_prev: [0.0; 2],
            y: [0.0; 2],
            env: [0.0; 2],
            sel: ChannelMode::Mix,
        }
    }

    #[inline]
    fn pick(&mut self, l: f32, r: f32) -> f32 {
        match self.mode {
            ChannelMode::Left => return l,
            ChannelMode::Right => return r,
            ChannelMode::Mix => return 0.5 * (l + r),
            ChannelMode::Auto => {}
        }
        for (i, x) in [l, r].into_iter().enumerate() {
            let y = self.a * (self.y[i] + x - self.x_prev[i]);
            self.x_prev[i] = x;
            self.y[i] = y;
            let e = y * y;
            self.env[i] = if e > self.env[i] { e } else { self.env[i] * self.decay };
        }
        match self.sel {
            ChannelMode::Left => l,
            ChannelMode::Right => r,
            _ => 0.5 * (l + r),
        }
    }

    /// Re-evaluate the selection once per callback (hysteresis: 10 dB to switch to one
    /// side, back to mixing when within 4 dB).
    fn update(&mut self) {
        if self.mode != ChannelMode::Auto {
            return;
        }
        let (l, r) = (self.env[0] + 1e-12, self.env[1] + 1e-12);
        let ratio = l / r;
        self.sel = match self.sel {
            ChannelMode::Left if ratio > 2.5 => ChannelMode::Left,
            ChannelMode::Right if ratio < 0.4 => ChannelMode::Right,
            _ if ratio > 10.0 => ChannelMode::Left,
            _ if ratio < 0.1 => ChannelMode::Right,
            _ => ChannelMode::Mix,
        };
    }
}

fn build<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, mut prod: rtrb::Producer<f32>, mode: ChannelMode, mon: Option<Arc<Monitor>>) -> Result<cpal::Stream>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    let ch = cfg.channels.max(1) as usize;
    let mut picker = ChannelPicker::new(mode, cfg.sample_rate as f32);
    let stream = dev.build_input_stream::<T, _, _>(
        cfg,
        move |data: &[T], _| {
            let conv = |x: T| <f32 as FromSample<T>>::from_sample_(x);
            let mut monw = mon.as_ref().and_then(|m| m.writer());
            if ch == 1 {
                for x in data {
                    let s = conv(*x);
                    let _ = prod.push(s);
                    if let Some(w) = monw.as_mut() {
                        let _ = w.push(s);
                    }
                }
                return;
            }
            picker.update();
            for frame in data.chunks_exact(ch) {
                let s = picker.pick(conv(frame[0]), conv(frame[1]));
                let _ = prod.push(s);
                if let Some(w) = monw.as_mut() {
                    let _ = w.push(s);
                }
            }
        },
        |e| eprintln!("[mic] stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

fn build_any(dev: &cpal::Device, fmt: SampleFormat, cfg: cpal::StreamConfig, prod: rtrb::Producer<f32>, mode: ChannelMode, mon: Option<Arc<Monitor>>) -> Result<cpal::Stream> {
    match fmt {
        SampleFormat::F32 => build::<f32>(dev, cfg, prod, mode, mon),
        SampleFormat::I16 => build::<i16>(dev, cfg, prod, mode, mon),
        SampleFormat::U16 => build::<u16>(dev, cfg, prod, mode, mon),
        SampleFormat::I32 => build::<i32>(dev, cfg, prod, mode, mon),
        SampleFormat::F64 => build::<f64>(dev, cfg, prod, mode, mon),
        other => Err(anyhow!("unsupported sample format {other:?}")),
    }
}

pub fn open_input(name: Option<&str>, prod: rtrb::Producer<f32>, mode: ChannelMode, mon: Option<Arc<Monitor>>) -> Result<MicStream> {
    let dev = find_device(name).ok_or_else(|| anyhow!("no microphone found"))?;
    let sup = dev.default_input_config()?;
    let fmt = sup.sample_format();
    let mut cfg = sup.config();
    // Small buffers = low latency. On failure the caller retries with
    // `open_input_default_buffer` and a fresh ring buffer (producers can't be cloned).
    cfg.buffer_size = cpal::BufferSize::Fixed(256);
    let sr = cfg.sample_rate;
    let channels = cfg.channels;
    let stream = build_any(&dev, fmt, cfg, prod, mode, mon)?;
    stream.play()?;
    Ok(MicStream { _stream: stream, sr, name: device_name(&dev), channels })
}

/// Open with the driver's default buffer size (used if a fixed small buffer fails).
pub fn open_input_default_buffer(name: Option<&str>, prod: rtrb::Producer<f32>, mode: ChannelMode, mon: Option<Arc<Monitor>>) -> Result<MicStream> {
    let dev = find_device(name).ok_or_else(|| anyhow!("no microphone found"))?;
    let sup = dev.default_input_config()?;
    let fmt = sup.sample_format();
    let cfg = sup.config();
    let sr = cfg.sample_rate;
    let channels = cfg.channels;
    let stream = build_any(&dev, fmt, cfg, prod, mode, mon)?;
    stream.play()?;
    Ok(MicStream { _stream: stream, sr, name: device_name(&dev), channels })
}

/// Preferred sample rate of a device (to size the ring buffer before opening).
pub fn device_rate(name: Option<&str>) -> Option<u32> {
    find_device(name).and_then(|d| d.default_input_config().ok()).map(|c| c.sample_rate())
}

/// A mic that only feeds a monitor ring (the voice mixed into the friends' output);
/// nothing reads its detector side.
pub fn open_tap(name: Option<&str>, mon: Arc<Monitor>) -> Result<MicStream> {
    let dev = find_device(name).ok_or_else(|| anyhow!("no microphone found"))?;
    let sup = dev.default_input_config()?;
    let fmt = sup.sample_format();
    let cfg = sup.config();
    let sr = cfg.sample_rate;
    let channels = cfg.channels;
    let (prod, _cons) = rtrb::RingBuffer::<f32>::new(1);
    mon.set_input_rate(sr);
    let stream = build_any(&dev, fmt, cfg, prod, ChannelMode::Mix, Some(mon))?;
    stream.play()?;
    Ok(MicStream { _stream: stream, sr, name: device_name(&dev), channels })
}
