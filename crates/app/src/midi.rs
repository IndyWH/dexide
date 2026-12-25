//! MIDI ports.

use std::sync::{Arc, LazyLock};

use crossbeam_queue::ArrayQueue;
use dexide_core::{Command, Settings, Shared};
use midir::{Ignore, MidiInput, MidiInputConnection, MidiOutput, MidiOutputConnection};

/// Bytes on their way out, from the audio thread to the window's.
pub static MIDI_OUT: LazyLock<ArrayQueue<u8>> = LazyLock::new(|| ArrayQueue::new(65536));

#[derive(Default)]
pub struct Ports {
    inputs: Vec<String>,
    outputs: Vec<String>,
    open: Vec<MidiInputConnection<()>>,
    output: Option<MidiOutputConnection>,
    pub problem: String,
    message: Vec<u8>,
}

impl Ports {
    pub fn new(shared: &Arc<Shared>, settings: &Settings) -> Self {
        LazyLock::force(&MIDI_OUT);
        let mut p = Self::default();
        p.refresh();
        p.open(shared, settings);
        p
    }

    pub fn inputs(&self) -> &[String] {
        &self.inputs
    }

    pub fn outputs(&self) -> &[String] {
        &self.outputs
    }

    pub fn refresh(&mut self) {
        self.inputs = MidiInput::new("Dexide")
            .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).filter(|n| !is_ours(n)).collect())
            .unwrap_or_default();
        self.outputs = MidiOutput::new("Dexide")
            .map(|m| m.ports().iter().filter_map(|p| m.port_name(p).ok()).filter(|n| !is_ours(n)).collect())
            .unwrap_or_default();
    }

    /// Connects to the chosen ports, or to every one until the user makes a choice.
    pub fn open(&mut self, shared: &Arc<Shared>, settings: &Settings) {
        self.open.clear();
        self.output = None;
        self.problem.clear();
        for name in self.inputs.iter().filter(|n| settings.listens_to(n)) {
            match connect(name, shared) {
                Ok(c) => self.open.push(c),
                Err(e) => self.problem = format!("{name} could not be opened: {e}"),
            }
        }
        if let Some(want) = &settings.midi_output {
            let made = MidiOutput::new("Dexide").map_err(|e| e.to_string()).and_then(|m| {
                let port = m.ports().into_iter().find(|p| m.port_name(p).as_ref() == Ok(want));
                m.connect(&port.ok_or("it is not plugged in")?, "Dexide out").map_err(|e| e.to_string())
            });
            match made {
                Ok(c) => self.output = Some(c),
                Err(e) => self.problem = format!("{want} could not be opened: {e}"),
            }
        }
    }

    /// Sends what the audio thread has put aside.
    pub fn send(&mut self) {
        while let Some(b) = MIDI_OUT.pop() {
            self.message.push(b);
            if b == 0xf7 {
                if let Some(out) = &mut self.output {
                    if let Err(e) = out.send(&self.message) {
                        self.problem = format!("Sending failed: {e}");
                    }
                }
                self.message.clear();
            }
        }
    }
}

/// Our own ports, and the system's loopback that every Linux machine has.
fn is_ours(name: &str) -> bool {
    name.starts_with("Dexide") || name.starts_with("Midi Through")
}

fn connect(name: &str, shared: &Arc<Shared>) -> Result<MidiInputConnection<()>, String> {
    let mut input = MidiInput::new("Dexide").map_err(|e| e.to_string())?;
    input.ignore(Ignore::TimeAndActiveSense);
    let port = input.ports().into_iter().find(|p| input.port_name(p).as_deref() == Ok(name)).ok_or("it is not plugged in")?;
    let shared = shared.clone();
    input
        .connect(
            &port,
            "Dexide in",
            move |_, data, _| match *data {
                [0xf0, ..] => shared.push(Command::Sysex(data.into())),
                [a, b, c] => shared.midi([a, b, c]),
                [a, b] => shared.midi([a, b, 0]),
                _ => {}
            },
            (),
        )
        .map_err(|e| e.to_string())
}
