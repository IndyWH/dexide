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
    assert_eq!((p.id.as_str(), index::MPE_BEND), ("op3frequencyFine", index::ARP - 1));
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

#[test]
fn the_arp_plays_through_the_whole_machine() {
    use dexide_core::params::index::{ARP, arp};
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let mut out = [0f32; 256];
    shared.set(ARP + arp::ON, 1.0);
    shared.set(ARP + arp::HOLD, 1.0);
    let keys: [[u8; 3]; 4] = [[0x90, 57, 100], [0x90, 60, 100], [0x90, 64, 100], [0x90, 67, 100]];
    let events: Vec<Event> = keys.iter().map(|k| Event { at: 0, data: k }).collect();
    let (mut steps, mut loudest) = (Vec::new(), 0f32);
    for i in 0..400 {
        let calls = memory_calls(|| core.process(&mut out, if i == 0 { &events } else { &[] }));
        assert_eq!(calls, 0, "no memory requests with the arp on, buffer {i}");
        loudest = out.iter().fold(loudest, |m, s| m.max(s.abs()));
        let step = shared.meters.arp_step.load(Relaxed);
        if steps.last() != Some(&step) {
            steps.push(step);
        }
    }
    assert!(loudest > 0.01);
    steps.retain(|s| *s != usize::MAX);
    assert!(steps.len() > 16 && steps.windows(2).all(|w| w[1] == (w[0] + 1) % 16), "{steps:?}");
    assert_eq!(dexide_core::arp::chord(&shared).notes(), [57, 60, 64, 67]);

    // The keys come up and the chord plays on. "Let go" ends it and the sound dies away.
    [57, 60, 64, 67].iter().for_each(|n| shared.midi([0x80, *n, 0]));
    core.process(&mut out, &[]);
    assert!(core.arp_is_playing());
    shared.push(Command::LetGo);
    (0..4000).for_each(|_| core.process(&mut out, &[]));
    assert!(!core.arp_is_playing() && core.synth.active_voices() == 0);

    // The computer keyboard and MIDI ports come by another road.
    shared.midi([0x90, 60, 100]);
    core.process(&mut out, &[]);
    assert!(core.arp_is_playing());
    shared.set(ARP + arp::ON, 0.0);
    core.process(&mut out, &[]);
    assert!(!core.arp_is_playing() && core.synth.active_voices() > 0, "the key sounds as it is");
    shared.midi([0x80, 60, 0]);
    (0..4000).for_each(|_| core.process(&mut out, &[]));
    assert_eq!(core.synth.active_voices(), 0);

    // The sound card goes away in the middle of a chord, and one key comes up before it is back.
    for on in [1.0, 0.0] {
        shared.set(ARP + arp::ON, on);
        shared.set(ARP + arp::HOLD, 0.0);
        [60, 64, 67].iter().for_each(|n| shared.midi([0x90, *n, 100]));
        core.process(&mut out, &[]);
        shared.midi([0x80, 64, 0]);
        core = AudioCore::again(shared.clone(), 44100.0);
        (0..8).for_each(|_| core.process(&mut out, &[]));
        assert_eq!(core.arp_is_playing(), on > 0.5);
        if on > 0.5 {
            assert_eq!(dexide_core::arp::chord(&shared).notes(), [60, 67]);
        }
        [60, 67].iter().for_each(|n| shared.midi([0x80, *n, 0]));
        (0..4000).for_each(|_| core.process(&mut out, &[]));
        assert_eq!(core.synth.active_voices(), 0, "nothing hangs");
    }

    // Lights set by hand belong to the project, and a new rhythm clears them.
    shared.arp_flips.store(0b101, Relaxed);
    let other = Shared::new();
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.arp_flips.load(Relaxed), 0b101);
    other.set(ARP + arp::BEATS, 7.0);
    assert_eq!(other.arp_flips.load(Relaxed), 0);
}

#[test]
fn the_chords_play_through_the_whole_machine() {
    use dexide_core::{
        Transport,
        engine::chords::{Pad, Song},
        params::index::{ARP, CHORDS, arp, chords},
    };
    let shared = Shared::new();
    let mut core = AudioCore::new(shared.clone(), 48000.0);
    let mut out = [0f32; 480];
    let place = |s: &Shared| s.meters.chord_place.load(Relaxed);
    shared.set(CHORDS + chords::ON, 1.0);
    core.process(&mut out, &[]);
    assert_eq!((place(&shared), core.synth.active_voices()), (usize::MAX, 0), "it waits for Play");

    // Two bars at 120 are 4 seconds.
    shared.playing.store(true, Relaxed);
    let (mut pads, mut loudest) = (Vec::new(), 0f32);
    for i in 0..400 {
        let calls = memory_calls(|| core.process(&mut out, &[]));
        assert_eq!(calls, 0, "no memory requests, buffer {i}");
        loudest = out.iter().fold(loudest, |m, s| m.max(s.abs()));
        let pad = shared.meters.chord_pad.load(Relaxed);
        if pads.last() != Some(&pad) {
            pads.push(pad);
        }
    }
    assert!(loudest > 0.01);
    assert_eq!(pads, [0, 4], "C, then G");
    assert!((31 * 256..=32 * 256).contains(&place(&shared)), "{}", place(&shared));

    // With the arp on, it takes the chords, and a key plays a tune on top.
    shared.set(ARP + arp::ON, 1.0);
    shared.set(ARP + arp::HOLD, 1.0);
    core.process(&mut out, &[]);
    shared.midi([0x90, 84, 100]);
    for i in 0..190 {
        let calls = memory_calls(|| core.process(&mut out, &[]));
        assert_eq!(calls, 0, "no memory requests with the arp on, buffer {i}");
    }
    let held = |s: &Shared| dexide_core::arp::chord(s).notes().iter().map(|n| n % 12).collect::<Vec<_>>();
    assert_eq!(held(&shared), [9, 0, 4, 9], "A minor, and not the key");
    assert_ne!(shared.meters.arp_step.load(Relaxed), usize::MAX);
    assert_eq!(shared.meters.keys[2].load(Relaxed), 1 << (84 - 64), "only the key counts as a key");

    // The sound card goes away and comes back: the line goes on where it was.
    let before = place(&shared);
    core = AudioCore::again(shared.clone(), 48000.0);
    core.process(&mut out, &[]);
    assert!(place(&shared).abs_diff(before) < 256, "{before} {}", place(&shared));
    shared.midi([0x80, 84, 0]);

    // Stop: all of it ends, even with an arp that keeps playing by hand.
    shared.playing.store(false, Relaxed);
    (0..2000).for_each(|_| core.process(&mut out, &[]));
    assert!(!core.arp_is_playing());
    assert_eq!(core.synth.active_voices(), 0, "nothing hangs");

    // A pad sounds even when the line is off.
    shared.set(ARP + arp::ON, 0.0);
    shared.set(CHORDS + chords::ON, 0.0);
    shared.push(Command::Pad(3, true));
    (0..10).for_each(|_| core.process(&mut out, &[]));
    assert_eq!(core.synth.active_voices(), 4);
    shared.push(Command::Pad(3, false));
    (0..2000).for_each(|_| core.process(&mut out, &[]));
    assert!(core.synth.active_voices() == 0 && !core.is_awake());

    // In a music program the song says when, and the arp keeps to its bars.
    shared.set(ARP + arp::ON, 1.0);
    shared.set(CHORDS + chords::ON, 1.0);
    core.process_in_song(&mut out, &[], &Transport { tempo: Some(100.0), beat: Some(5.0) });
    assert_eq!(shared.meters.chord_pad.load(Relaxed), 4, "bar 2 has G");
    assert_eq!(shared.meters.arp_step.load(Relaxed), 4);
    core.process_in_song(&mut out, &[], &Transport { tempo: Some(100.0), beat: None });
    assert_eq!(place(&shared), usize::MAX);
    assert!(core.is_awake(), "it listens for the song to start");

    // The song is saved with the project.
    let mut song = Song::from_set(12);
    song.pads[2] = Pad { turn: 2, ..Pad::from_notes(&[50, 57, 65], 7) };
    song.parts[0].remove(1);
    song.parts[5].bars = 2;
    song.parts[5].append(12, 7);
    shared.set_song(&song);
    let other = Shared::new();
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.song(), song);
    // A part that was made shorter keeps what lies beyond its end.
    song.parts[0].bars = 2;
    shared.set_song(&song);
    other.load_state(&shared.save_state()).unwrap();
    assert_eq!(other.song(), song);
    // Projects from before there were chords get the first set.
    let old = br#"{"version":1,"params":{}}"#;
    other.load_state(old).unwrap();
    assert_eq!(other.song(), Song::default());
}

#[test]
fn zero_has_no_sign() {
    for p in params().iter().filter(|p| p.min < 0.0) {
        for v in [-0.0, -0.3] {
            let shown = p.show(p.snap(v));
            assert!(!shown.starts_with("-0") || p.kind == Kind::Float, "{}: {shown}", p.name);
        }
    }
}
