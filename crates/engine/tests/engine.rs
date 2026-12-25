use dexide_engine::{
    Cartridge, Engine, Event, MonoPriority, NoHost, Program, Synth, Tuning,
    program::{LoadResult, SYSEX_SIZE, offset},
};

const RATE: f64 = 48000.0;

fn render(s: &mut Synth, seconds: f64) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * RATE) as usize];
    for part in out.chunks_mut(256) {
        s.process(part, &[], &mut NoHost);
    }
    out
}

/// Pitch from the number of times the wave crosses zero going up.
fn pitch(wave: &[f32]) -> f64 {
    let ups: Vec<usize> = (1..wave.len()).filter(|i| wave[i - 1] < 0.0 && wave[*i] >= 0.0).collect();
    (ups.len() - 1) as f64 * RATE / (ups[ups.len() - 1] - ups[0]) as f64
}

#[test]
fn init_voice_is_a_sine_at_concert_pitch() {
    for engine in [Engine::Modern, Engine::MarkI, Engine::Opl] {
        let mut s = Synth::new(RATE);
        s.engine = engine;
        s.note_on(1, 69, 100);
        let wave = render(&mut s, 1.0);
        let hz = pitch(&wave[4800..]);
        assert!((hz - 440.0).abs() < 0.5, "{engine:?} plays {hz} Hz");
    }
}

#[test]
fn a_released_note_ends() {
    let mut s = Synth::new(RATE);
    s.note_on(1, 60, 100);
    render(&mut s, 0.2);
    assert_eq!(s.active_voices(), 1);
    s.note_off(1, 60);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 0);
    assert!(render(&mut s, 0.5)[12000..].iter().all(|x| x.abs() < 1e-4));
}

#[test]
fn buffer_size_does_not_change_the_sound() {
    let play = |size: usize| {
        let mut s = Synth::new(RATE);
        s.note_on(1, 50, 100);
        let mut out = vec![0.0; 6000];
        for part in out.chunks_mut(size) {
            s.process(part, &[], &mut NoHost);
        }
        out
    };
    assert_eq!(play(1), play(64));
    assert_eq!(play(333), play(6000));
}

/// All six operators in step, at full level and struck hard, reach past the 16-bit limit.
#[test]
fn loud_peaks_are_limited_on_the_right_side() {
    let mut p = Program::init_voice();
    p.0[offset::ALGORITHM] = 31;
    for op in 0..6 {
        p.0[op * 21 + 15] = 7; // velocity sensitivity
        p.0[op * 21 + 16] = 99;
    }
    let play = |fault: bool| {
        let mut s = Synth::new(RATE);
        s.dexed_clipping = fault;
        s.load_program(&p);
        s.note_on(1, 40, 127);
        render(&mut s, 0.5)
    };
    let jump = |w: Vec<f32>| w.windows(2).map(|p| (p[1] - p[0]).abs()).fold(0.0, f32::max);
    assert!(jump(play(true)) > 1.0, "this voice should show Dexed's fault");
    assert!(jump(play(false)) < 0.2);
}

#[test]
fn seventeen_notes_steal_one_voice() {
    let mut s = Synth::new(RATE);
    (40..57).for_each(|k| s.note_on(1, k, 100));
    render(&mut s, 0.05);
    assert_eq!(s.active_voices(), 16);
}

#[test]
fn mono_plays_the_note_with_priority() {
    for (priority, want) in [(MonoPriority::Low, 48), (MonoPriority::High, 72), (MonoPriority::Last, 60)] {
        let mut s = Synth::new(RATE);
        s.set_mono(true, priority);
        [72, 48, 60].iter().for_each(|k| s.note_on(1, *k, 100));
        let wave = render(&mut s, 0.6);
        let hz = pitch(&wave[9600..]);
        let expected = 440.0 * 2f64.powf((want - 69) as f64 / 12.0);
        assert!((hz - expected).abs() < 1.0, "{priority:?}: {hz} is not {expected}");
        assert_eq!(s.active_voices(), 1);
    }
}

#[test]
fn sustain_pedal_holds_notes() {
    let mut s = Synth::new(RATE);
    let midi = |s: &mut Synth, m: [u8; 3]| s.midi(&m, &mut NoHost);
    midi(&mut s, [0xb0, 64, 127]);
    midi(&mut s, [0x90, 60, 100]);
    midi(&mut s, [0x80, 60, 0]);
    render(&mut s, 1.0);
    assert_eq!(s.active_voices(), 1);
    midi(&mut s, [0xb0, 64, 0]);
    render(&mut s, 0.5);
    assert_eq!(s.active_voices(), 0);
}

/// Dexed wraps notes that a low transpose takes below zero round to very high ones.
#[test]
fn very_low_notes_stay_low() {
    let mut s = Synth::new(RATE);
    let mut p = Program::init_voice();
    p.0[offset::TRANSPOSE] = 0;
    s.load_program(&p);
    s.note_on(1, 20, 100);
    let wave = render(&mut s, 2.0);
    let expected = 440.0 * 2f64.powf((20.0 - 24.0 - 69.0) / 12.0);
    let hz = pitch(&wave[9600..]);
    assert!((hz - expected).abs() < 0.5, "{hz} is not {expected}");
}

#[test]
fn packing_a_voice_and_back_changes_nothing() {
    let mut cart = Cartridge::default();
    let mut p = Program::init_voice();
    for (i, b) in p.0[..145].iter_mut().enumerate() {
        *b = (i * 37 % (dexide_engine::program::max_value(i) as usize + 1)) as u8;
    }
    p.set_name("ROUND TRIP");
    cart.pack(&p, 17);
    assert_eq!(cart.unpack(17), p);
    let (again, result) = Cartridge::parse(&cart.to_sysex());
    assert!(result == LoadResult::Ok && again.unpack(17) == p);
}

/// Dexed silences operator 6 here instead.
#[test]
fn an_operator_that_is_off_is_saved_silent() {
    for op in 1..=6usize {
        let mut p = Program::init_voice();
        (0..6).for_each(|b| p.0[b * 21 + 16] = 80);
        p.0[offset::OP_SWITCH] &= !(1 << (6 - op));
        let mut cart = Cartridge::default();
        cart.pack(&p, 0);
        let q = cart.unpack(0);
        for other in 1..=6usize {
            let level = q.0[(6 - other) * 21 + 16];
            assert_eq!(level, if other == op { 0 } else { 80 }, "operator {other} with {op} off");
        }
    }
}

#[test]
fn a_bank_is_found_behind_another_message() {
    let mut file = vec![0xf0, 0x43, 0, 0, 1, 0x1b, 0xf7];
    let mut cart = Cartridge::default();
    let mut p = Program::init_voice();
    p.set_name("HERE");
    cart.pack(&p, 0);
    file.extend(cart.to_sysex());
    let (found, result) = Cartridge::parse(&file);
    assert_eq!(result, LoadResult::Ok);
    assert_eq!(found.name(0).trim(), "HERE");
}

/// A simple random generator, so that failures repeat.
struct Random(u64);
impl Random {
    fn next(&mut self) -> u8 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u8
    }
}

/// Damaged files and nonsense MIDI must never crash the engine or make it produce a non-number.
#[test]
fn garbage_does_no_harm() {
    let mut r = Random(1);
    let rounds = std::env::var("DEXIDE_ROUNDS").ok().and_then(|v| v.parse().ok()).unwrap_or(150);
    for round in 0..rounds {
        let mut s = Synth::new([8000.0, 44100.0, 192000.0][round % 3]);
        s.engine = Engine::from_index(round as i32 % 3);
        s.set_mpe(round % 4 == 0, r.next() as i32 % 97);
        s.set_mono(round % 5 == 0, MonoPriority::Low);
        let junk: Vec<u8> = (0..SYSEX_SIZE).map(|_| r.next()).collect();
        s.cartridge = Cartridge::parse(&junk).0;
        let mut out = [0f32; 500];
        for _ in 0..12 {
            let messages: Vec<[u8; 3]> = (0..12).map(|_| [r.next() | 0x80, r.next(), r.next()]).collect();
            let events: Vec<Event> =
                messages.iter().enumerate().map(|(i, m)| Event { at: i * 40, data: &m[..] }).collect();
            s.process(&mut out, &events, &mut NoHost);
            assert!(out.iter().all(|x| x.is_finite()));
            for i in 0..8 {
                s.set_voice_byte((r.next() as usize + i) % 156, r.next() & 0x7f);
            }
        }
    }
}

#[test]
fn scales_and_maps() {
    let scl = "! test\n!\nPythagorean fifth and octave\n 2\n!\n3/2\n2/1\n";
    let t = Tuning::from_scala(Some(scl), None).unwrap();
    let c = t.frequency(60);
    assert!((t.frequency(61) / c - 1.5).abs() < 1e-4);
    assert!((t.frequency(62) / c - 2.0).abs() < 1e-4);
    assert!((t.frequency(59) / c - 0.75).abs() < 1e-4);
    assert_eq!(t.scale_length(), 2);

    let kbm = "0\n0\n127\n60\n69\n432.0\n12\n";
    let t = Tuning::from_scala(None, Some(kbm)).unwrap();
    assert!((t.frequency(69) - 432.0).abs() < 0.01);

    for bad in ["", "x\n", "name\n0\n", "name\n3\n3/2\n", "name\n1\nhello\n", "name\n1\n0/1\n"] {
        assert!(Tuning::from_scala(Some(bad), None).is_err(), "{bad:?} was accepted");
    }
    for bad in ["", "1\n2\n", "a\nb\n", "2\n0\n127\n60\n69\n440.0\n12\n1\n", "0\n0\n127\n60\n69\n0\n12\n"] {
        assert!(Tuning::from_scala(None, Some(bad)).is_err(), "{bad:?} was accepted");
    }
}
