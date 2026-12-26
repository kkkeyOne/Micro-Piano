//! Speaker output driving the piano synth.

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use crossbeam_channel::Receiver;
use std::sync::Arc;

use super::monitor::{Monitor, MonitorReader};
use super::samples::SampleBank;
use super::synth::{Synth, SynthCmd};

pub enum OutMsg {
    Cmd(SynthCmd),
    Bank(Arc<SampleBank>),
}

pub struct AudioOut {
    _stream: cpal::Stream,
    pub sr: u32,
    pub name: String,
}

fn device_name(d: &cpal::Device) -> String {
    d.description().map(|x| x.name().to_string()).unwrap_or_else(|_| "Unknown".into())
}

pub fn list_outputs() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(devs) = cpal::default_host().output_devices() {
        for d in devs {
            let n = device_name(&d);
            if !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

fn find_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(name) = name {
        if let Ok(devs) = host.output_devices() {
            for d in devs {
                if device_name(&d) == name {
                    return Some(d);
                }
            }
        }
    }
    host.default_output_device()
}

/// Exact match only: the friends' output must never fall back to the speakers.
fn find_exact(name: &str) -> Option<cpal::Device> {
    cpal::default_host().output_devices().ok()?.find(|d| device_name(d) == name)
}

fn build<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, mut synth: Synth, rx: Receiver<OutMsg>, mut mon: MonitorReader, mirror: Arc<Monitor>) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = cfg.channels.max(1) as usize;
    let mut buf: Vec<f32> = vec![0.0; 8192];
    let stream = dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            while let Ok(m) = rx.try_recv() {
                match m {
                    OutMsg::Cmd(c) => synth.handle(c),
                    OutMsg::Bank(b) => synth.set_bank(b),
                }
            }
            if buf.len() < data.len() {
                buf.resize(data.len(), 0.0);
            }
            let b = &mut buf[..data.len()];
            synth.render(b, ch);
            mon.mix(b, ch);
            // the same sound, in mono, for the second output (friends in voice chat)
            if let Some(mut w) = mirror.writer() {
                let k = 1.0 / ch as f32;
                for fr in b.chunks_exact(ch) {
                    let _ = w.push(fr.iter().sum::<f32>() * k);
                }
            }
            for (o, s) in data.iter_mut().zip(b.iter()) {
                *o = <T as FromSample<f32>>::from_sample_(*s);
            }
        },
        |e| eprintln!("[out] stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

pub fn open_output(name: Option<&str>, bank: Option<Arc<SampleBank>>, rx: Receiver<OutMsg>, volume: f32, monitor: Arc<Monitor>, mirror: Arc<Monitor>) -> Result<AudioOut> {
    let dev = find_device(name).ok_or_else(|| anyhow!("no audio output found"))?;
    let sup = dev.default_output_config()?;
    let fmt = sup.sample_format();
    let mut cfg = sup.config();
    cfg.buffer_size = cpal::BufferSize::Fixed(256);
    let sr = cfg.sample_rate;
    mirror.set_input_rate(sr);
    let make = |cfg: cpal::StreamConfig, rx: Receiver<OutMsg>| -> Result<cpal::Stream> {
        let mut synth = Synth::new(bank.clone(), sr as f32);
        synth.handle(SynthCmd::Volume(volume));
        let mon = MonitorReader::new(monitor.clone(), sr);
        match fmt {
            SampleFormat::F32 => build::<f32>(&dev, cfg, synth, rx, mon, mirror.clone()),
            SampleFormat::I16 => build::<i16>(&dev, cfg, synth, rx, mon, mirror.clone()),
            SampleFormat::U16 => build::<u16>(&dev, cfg, synth, rx, mon, mirror.clone()),
            SampleFormat::I32 => build::<i32>(&dev, cfg, synth, rx, mon, mirror.clone()),
            SampleFormat::F64 => build::<f64>(&dev, cfg, synth, rx, mon, mirror.clone()),
            other => Err(anyhow!("unsupported sample format {other:?}")),
        }
    };
    let stream = match make(cfg.clone(), rx.clone()) {
        Ok(s) => s,
        Err(_) => {
            cfg.buffer_size = cpal::BufferSize::Default;
            make(cfg, rx)?
        }
    };
    stream.play()?;
    Ok(AudioOut { _stream: stream, sr, name: device_name(&dev) })
}

fn build_mix<T>(dev: &cpal::Device, cfg: cpal::StreamConfig, mut readers: Vec<MonitorReader>) -> Result<cpal::Stream>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let ch = cfg.channels.max(1) as usize;
    let mut buf: Vec<f32> = vec![0.0; 8192];
    let stream = dev.build_output_stream::<T, _, _>(
        cfg,
        move |data: &mut [T], _| {
            if buf.len() < data.len() {
                buf.resize(data.len(), 0.0);
            }
            let b = &mut buf[..data.len()];
            b.fill(0.0);
            for r in readers.iter_mut() {
                r.mix(b, ch);
            }
            for (o, s) in data.iter_mut().zip(b.iter()) {
                *o = <T as FromSample<f32>>::from_sample_(s.clamp(-1.0, 1.0));
            }
        },
        |e| eprintln!("[out2] stream error: {e}"),
        None,
    )?;
    Ok(stream)
}

/// Second output («для друзей», e.g. a virtual cable that a voice chat uses as its mic):
/// plays whatever the given rings carry — the main output's sound and, optionally, the voice mic.
pub fn open_mix_output(name: &str, sources: &[Arc<Monitor>]) -> Result<AudioOut> {
    let dev = find_exact(name).ok_or_else(|| anyhow!("устройство не найдено"))?;
    let sup = dev.default_output_config()?;
    let fmt = sup.sample_format();
    let mut cfg = sup.config();
    // a voice chat doesn't need tiny buffers; a bit more cushion keeps it click-free
    cfg.buffer_size = cpal::BufferSize::Fixed(480);
    let sr = cfg.sample_rate;
    let make = |cfg: cpal::StreamConfig| -> Result<cpal::Stream> {
        let readers: Vec<MonitorReader> = sources.iter().map(|m| MonitorReader::new(m.clone(), sr)).collect();
        match fmt {
            SampleFormat::F32 => build_mix::<f32>(&dev, cfg, readers),
            SampleFormat::I16 => build_mix::<i16>(&dev, cfg, readers),
            SampleFormat::U16 => build_mix::<u16>(&dev, cfg, readers),
            SampleFormat::I32 => build_mix::<i32>(&dev, cfg, readers),
            SampleFormat::F64 => build_mix::<f64>(&dev, cfg, readers),
            other => Err(anyhow!("unsupported sample format {other:?}")),
        }
    };
    let stream = match make(cfg.clone()) {
        Ok(s) => s,
        Err(_) => {
            cfg.buffer_size = cpal::BufferSize::Default;
            make(cfg)?
        }
    };
    stream.play()?;
    Ok(AudioOut { _stream: stream, sr, name: device_name(&dev) })
}
