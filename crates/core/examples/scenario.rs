//! Plays a scenario file and writes the raw samples, for comparison with the original Dexed.
//! The file format is described in `tests/reference/README.md`.

use dexide_core::{AudioCore, Bank, Shared, banks, engine::Event, params};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let text = std::fs::read_to_string(&args[1]).unwrap();
    let mut out = Vec::new();
    let (mut rate, mut block) = (48000.0, 512usize);
    let shared = Shared::new();
    let mut core: Option<AudioCore> = None;
    let mut queue: Vec<(usize, Vec<u8>)> = Vec::new();
    let mut spent = std::time::Duration::ZERO;
    let quirks = args.get(3).is_none_or(|a| a != "fixed");
    let read = |p: &str| Some(std::fs::read_to_string(p).unwrap());
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w[..] {
            ["rate", r] => rate = r.parse().unwrap(),
            ["block", b] => block = b.parse().unwrap(),
            ["set", id, v] => {
                let i = params::find(id).unwrap_or_else(|| panic!("no {id}"));
                let (p, v) = (&params::params()[i], v.parse::<f32>().unwrap());
                // JUCE sends a value through 0..1 and back and rounds it to steps of 0.001.
                let v = if p.is_stepped() {
                    v
                } else {
                    let back = |n: f32| {
                        let v = p.min + (p.max - p.min) * n;
                        (p.min + 0.001 * ((v - p.min) / 0.001 + 0.5).floor()).clamp(p.min, p.max)
                    };
                    let to = |v: f32| (v - p.min) / (p.max - p.min);
                    back(to(back(to(v))))
                };
                shared.set(i, v);
            }
            ["cart", f] => shared.load_bank(Bank { ..banks::open(f.as_ref()).unwrap().0 }),
            ["prog", n] => shared.select(n.parse().unwrap()),
            ["scl", f] => shared.set_tuning(read(f), shared.tuning().kbm).unwrap(),
            ["kbm", f] => shared.set_tuning(shared.tuning().scl, read(f)).unwrap(),
            ["savecart", f, n] => {
                shared.store_voice(n.parse().unwrap(), &shared.voice_name());
                banks::save(&shared.bank().cartridge, f.as_ref()).unwrap();
            }
            ["m", at, ref bytes @ ..] => queue
                .push((at.parse().unwrap(), bytes.iter().map(|b| u8::from_str_radix(b, 16).unwrap()).collect())),
            ["run", n] => {
                let core = core.get_or_insert_with(|| {
                    let mut c = AudioCore::new(shared.clone(), rate);
                    c.synth.dexed_clipping = quirks;
                    c
                });
                queue.sort_by_key(|e| e.0);
                for _ in 0..n.parse().unwrap() {
                    let mut buf = vec![0f32; block];
                    let events: Vec<Event> = queue.iter().map(|(at, data)| Event { at: *at, data }).collect();
                    let t = std::time::Instant::now();
                    core.process(&mut buf, &events);
                    spent += t.elapsed();
                    queue.clear();
                    out.extend(buf.iter().flat_map(|s| s.to_le_bytes()));
                }
            }
            _ => {}
        }
    }
    std::fs::write(&args[2], out).unwrap();
    eprintln!("seconds {}", spent.as_secs_f64());
}
