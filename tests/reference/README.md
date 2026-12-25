# Comparing Dexide with Dexed

You need a build of the original Dexed made with CMake and Ninja, plus Python with numpy.
The numbers in the main README were measured against Dexed commit 6b85c8e.

1. Build Dexed: `cmake -G Ninja -DCMAKE_BUILD_TYPE=RelWithDebInfo -DCMAKE_EXPORT_COMPILE_COMMANDS=ON DEXED` then `ninja Dexed_VST3`
2. Build the driver: `./build_dexed_driver.sh DEXED_BUILD /tmp/dexed_driver`
3. Build our side: `cargo build --release -p dexide-core --example scenario`
4. Write the scenarios: `python3 make_scenarios.py ../../assets/banks /tmp/scenarios 1500`
5. Compare: `python3 compare.py /tmp/scenarios /tmp/dexed_driver ../../target/release/examples/scenario`

## The scenario file

One command on each line.

| Line | Meaning |
|---|---|
| `rate 48000` | sample rate |
| `block 512` | samples in one buffer |
| `set cutoff 0.5` | set a parameter by its Dexed name |
| `cart FILE` | load a bank |
| `prog 3` | choose sound 3, counted from 0 |
| `scl FILE`, `kbm FILE` | load a scale or a keyboard map |
| `savecart FILE 3` | store the current sound in place 3 and save the bank |
| `m 20 90 3c 64` | send a MIDI message at sample 20 of the next buffer |
| `run 10` | play 10 buffers |

Our program copies Dexed's flipped loud peaks so the two can be compared. Add `fixed` as a last
argument to hear it without them.

## Speed and memory

`bench.c` loads a CLAP plugin on Linux and measures it.

1. Build Dexed for release: `cmake -G Ninja -DCMAKE_BUILD_TYPE=Release DEXED` then `ninja Dexed_CLAP`
2. Build the test program with the [CLAP headers](https://github.com/free-audio/clap):
   `gcc -O2 bench.c -I CLAP/include -o bench -ldl -lX11 -lm -lpthread`
3. Run it on each plugin: `./bench /full/path/Dexed.clap cpu`

`cpu` prints the processor time, and a number for each sound that is the same when the samples are the same.
`mem` prints the memory of one copy and of nine. `gui` opens the window and measures it.
`song` plays Dexide's chords and arp in a song and measures that.
