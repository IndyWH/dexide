use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::Cell,
    sync::atomic::Ordering::*,
};

use dexide_core::{
    AudioCore, Command, HostEvent, Shared, banks,
    engine::{Event, Program, program::checksum},
    params::{Kind, index, params},
};

thread_local!(static WATCH: Cell<Option<usize>> = const { Cell::new(None) });

/// Counts the memory requests of a thread that asks for it.
struct Counting;
fn count() {
    let _ = WATCH.try_with(|w| {
        if let Some(n) = w.get() {
            w.set(Some(n + 1));
        }
    });
}
// SAFETY: passes everything on to the system's allocator.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count();
        unsafe { System.alloc(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        count();
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static ALLOC: Counting = Counting;

fn memory_calls(f: impl FnOnce()) -> usize {
    WATCH.with(|w| w.set(Some(0)));
    f();
    WATCH.with(|w| w.take()).unwrap()
}

/// Asking the system for memory can take long, so the audio thread must not do it: not for notes,
/// not for a program change, not for a bank dump, not for a new tuning.
#[test]
fn the_audio_thread_never_asks_for_memory() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let bank = banks::built_in(3).cartridge.to_sysex();
    let voice = shared.program().to_sysex(0);
    let scl = "t\n2\n3/2\n2/1\n".to_string();
    let mut out = [0f32; 256];
    for i in 0..60 {
        match i {
            5 => shared.load_bank(banks::built_in(2)),
            8 => shared.select(7),
            12 => shared.set_tuning(Some(scl.clone()), None).unwrap(),
            15 => shared.set(index::ALGORITHM, 9.0),
            18 => shared.push(Command::SendBank),
            22 => shared.push(Command::Sysex(voice.as_slice().into())),
            25 => shared.set_tuning(None, None).unwrap(),
            30 => shared.learn(Some(index::CUTOFF)),
            _ => {}
        }
        let key = 40 + i as u8;
        let messages: [&[u8]; 5] = [
            &[0x90, key, 100],
            &[0xb0, 20, key],
            &[0xe0, 0, key],
            if i == 35 { &bank } else { &[0xc0, 3] },
            &[0xf0, 0x43, 0x20, 0x09, 0xf7],
        ];
        let events: Vec<Event> = messages.iter().map(|data| Event { at: 100, data }).collect();
        let n = memory_calls(|| {
            core.process(&mut out, &events);
            core.take_midi_out(|_| {});
        });
        assert_eq!(n, 0, "buffer {i}");
    }
    assert_eq!(shared.bank().cartridge.to_sysex(), bank);
}

#[test]
fn parameters_are_sound() {
    let mut ids: Vec<&str> = params().iter().map(|p| p.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), index::COUNT);
    for p in params() {
        assert!(p.min < p.max && p.snap(p.default) == p.default, "{}", p.id);
        if p.is_stepped() {
            for v in p.min as i32..=p.max as i32 {
                assert_eq!(p.read(&p.show(v as f32)), Some(v as f32), "{} at {v}", p.id);
                assert_eq!(p.denormalize(p.normalize(v as f32)), v as f32);
            }
        }
        if let Kind::Choice(c) = p.kind {
            assert_eq!(p.max as usize, c.len() - 1);
        }
    }
    let p = &params()[index::operator(3, index::op::FINE)];
    assert_eq!((p.id.as_str(), index::MPE_BEND), ("op3frequencyFine", index::COUNT - 1));
    assert_eq!(params()[index::ENGINE].id, "engineType");
    assert_eq!(params()[index::modulation(3, 3)].id, "modAftertouchEgBias");
}

#[test]
fn every_built_in_sound_survives_the_parameters() {
    let shared = Shared::new();
    for i in 0..banks::BUILT_IN.len() {
        let bank = banks::built_in(i);
        shared.load_bank(bank.clone());
        for slot in 0..32 {
            shared.select(slot);
            assert_eq!(shared.program(), bank.cartridge.unpack(slot), "{} {slot}", bank.name);
            assert!(!shared.is_edited());
        }
    }
}

#[test]
fn state_comes_back_whole() {
    let a = Shared::new();
    a.load_bank(banks::built_in(9));
    a.select(12);
    for (i, p) in params().iter().enumerate() {
        a.set(i, p.denormalize((i * 7 % 11) as f32 / 10.0));
    }
    a.set_voice_name("My name");
    a.map_cc(21, Some(index::CUTOFF));
    a.set_tuning(Some("t\n2\n3/2\n2/1\n".into()), None).unwrap();
    let saved = a.save_state();

    let b = Shared::new();
    b.load_state(&saved).unwrap();
    assert_eq!(b.save_state(), saved);
    assert_eq!(b.program(), a.program());
    assert_eq!(b.voice_name().trim(), "My name");
    assert_eq!(b.mapped_cc(index::CUTOFF), Some(21));
    assert!(b.is_edited());
    for i in 0..params().len() {
        assert_eq!(a.value(i), b.value(i), "{}", params()[i].id);
    }

    let before = b.save_state();
    for bad in [&b""[..], b"{", b"[1]", b"{\"version\": 99}"] {
        assert!(b.load_state(bad).is_err());
        assert_eq!(b.save_state(), before);
    }
}

#[test]
fn a_dx7_can_talk_to_us() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let mut out = [0f32; 64];
    let mut send = |core: &mut AudioCore, data: &[u8]| core.process(&mut out, &[Event { at: 0, data }]);

    // One parameter: algorithm (134) becomes 5, which the panel counts from 1.
    send(&mut core, &[0xf0, 0x43, 0x10, 0x01, 0x06, 4, 0xf7]);
    assert_eq!(shared.value(index::ALGORITHM), 5.0);
    assert_eq!(core.synth.program().0[134], 4);
    let mut told = false;
    while let Some(e) = shared.host_events.pop() {
        told |= e == HostEvent::Value(index::ALGORITHM, 5.0);
    }
    assert!(told, "the host has to hear of it");

    // Operators 1 and 3 on, the others off.
    send(&mut core, &[0xf0, 0x43, 0x10, 0x01, 0x1b, 0b101000, 0xf7]);
    let on: Vec<bool> = (1..=6).map(|op| shared.is_on(index::operator(op, index::op::SWITCH))).collect();
    assert_eq!(on, [true, false, true, false, false, false]);

    // A voice, then a request to send it back.
    let mut p = banks::built_in(1).cartridge.unpack(4);
    p.set_name("OVER MIDI");
    send(&mut core, &p.to_sysex(0));
    assert_eq!(shared.program(), p);
    send(&mut core, &[0xf0, 0x43, 0x20, 0x00, 0xf7]);
    let mut got = Vec::new();
    core.take_midi_out(|m| got.push(m.to_vec()));
    assert_eq!(got, [p.to_sysex(0).to_vec()]);
    assert_eq!(got[0][161], checksum(&got[0][6..161]));
}

#[test]
fn edits_can_be_sent_to_a_dx7() {
    let shared = Shared::new();
    shared.send_edits.store(true, Relaxed);
    shared.sysex_channel.store(2, Relaxed);
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    core.process(&mut [0.0; 64], &[]);
    core.take_midi_out(|_| {});
    let i = index::operator(6, index::op::OUT_LEVEL);
    shared.set(i, 42.0);
    core.process(&mut [0.0; 64], &[]);
    let mut got = Vec::new();
    core.take_midi_out(|m| got.push(m.to_vec()));
    assert_eq!(got, [vec![0xf0, 0x43, 0x12, 0, 16, 42, 0xf7]]);
}

#[test]
fn a_controller_can_be_learned() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let mut turn = |v: u8| core.process(&mut [0.0; 64], &[Event { at: 0, data: &[0xb0, 30, v] }]);
    shared.learn(Some(index::RESONANCE));
    turn(64);
    assert_eq!((shared.learning(), shared.mapped_cc(index::RESONANCE)), (None, Some(30)));
    turn(127);
    assert_eq!(shared.value(index::RESONANCE), 1.0);
}

#[test]
fn a_program_change_over_midi_shows_on_the_panel() {
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    core.process(&mut [0.0; 64], &[Event { at: 0, data: &[0xc0, 9] }]);
    assert_eq!(shared.slot(), 9);
    let want: Program = shared.bank().cartridge.unpack(9);
    assert_eq!(shared.program(), want);
    assert!(shared.rescan.load(Relaxed));
}

#[test]
fn fingerprint_changes_only_with_the_state() {
    let shared = Shared::new();
    let before = shared.fingerprint();
    assert_eq!(before, shared.fingerprint());
    let i = index::CUTOFF;
    shared.set(i, 0.25);
    let after = shared.fingerprint();
    assert_ne!(before, after);
    shared.select(5);
    assert_ne!(after, shared.fingerprint());

    // In silence the audio thread must leave it alone, or the window would redraw for nothing.
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let mut buf = [0f32; 256];
    (0..50).for_each(|_| core.process(&mut buf, &[]));
    let quiet = shared.fingerprint();
    (0..50).for_each(|_| core.process(&mut buf, &[]));
    assert_eq!(quiet, shared.fingerprint());
}
