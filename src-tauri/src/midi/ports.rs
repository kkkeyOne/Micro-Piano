//! Hardware / virtual MIDI ports (e.g. loopMIDI for sending notes to other apps).

use anyhow::{anyhow, Result};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

const CLIENT: &str = "Micro-Piano";

pub fn list_outputs() -> Vec<String> {
    let Ok(out) = MidiOutput::new(CLIENT) else { return vec![] };
    out.ports().iter().filter_map(|p| out.port_name(p).ok()).collect()
}

pub fn list_inputs() -> Vec<String> {
    let Ok(inp) = MidiInput::new(CLIENT) else { return vec![] };
    inp.ports().iter().filter_map(|p| inp.port_name(p).ok()).collect()
}

pub fn connect_output(name: &str) -> Result<MidiOutputConnection> {
    let out = MidiOutput::new(CLIENT).map_err(|e| anyhow!("{e}"))?;
    let ports = out.ports();
    let port = ports
        .iter()
        .find(|p| out.port_name(p).map(|n| n == name).unwrap_or(false))
        .ok_or_else(|| anyhow!("MIDI port not found: {name}"))?
        .clone();
    out.connect(&port, "Micro-Piano out").map_err(|e| anyhow!("{e}"))
}

pub fn connect_input<F>(name: &str, mut f: F) -> Result<MidiInputConnection<()>>
where
    F: FnMut(&[u8]) + Send + 'static,
{
    let mut inp = MidiInput::new(CLIENT).map_err(|e| anyhow!("{e}"))?;
    inp.ignore(Ignore::All);
    let ports = inp.ports();
    let port = ports
        .iter()
        .find(|p| inp.port_name(p).map(|n| n == name).unwrap_or(false))
        .ok_or_else(|| anyhow!("MIDI port not found: {name}"))?
        .clone();
    inp.connect(&port, "Micro-Piano in", move |_, msg, _| f(msg), ()).map_err(|e| anyhow!("{e}"))
}
