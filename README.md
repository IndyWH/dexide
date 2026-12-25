# Dexide

A six-operator FM synthesizer in Rust. It is a rewrite of [Dexed](https://github.com/asb2m10/dexed),
which models the Yamaha DX7 of 1983.

![The Dexide window](docs/dexide.png)

- **The same sound.** 509,080,612 samples were compared with Dexed. Every one matched.
- **Light.** 16 held notes take under 2% of one processor core. Nine copies in one song take 6 MB of memory.
- **A panel you can read.** Orange operators are the ones you hear. Teal operators shape them. You see all
  six and edit one at a time.
- **An arp built in.** Hold a chord and Dexide plays it for you, in time with your song.
- **A chord sequencer built in.** Pick chords, line them up, and Dexide plays them. It can feed the arp.
- **1,056 sounds included**, and it opens the `.syx` banks that DX7 players have shared for 40 years.
- **Free and open**, for Linux, Windows and Mac.

It runs in three ways:

- on its own, as a desktop app on Linux, Windows and macOS
- as a CLAP or VST3 plugin in a music program
- as an Audio Unit in Logic on a Mac

It loads and saves the same `.syx` files as Dexed and the DX7, and it comes with the 33 banks
(1,056 sounds) that Dexed carries.

## Hear it

https://github.com/user-attachments/assets/7591f97e-33f1-4405-9200-43769726e473

A 38-second clip. Turn the sound on. The chords play Pachelbel's Canon, then the arp joins in, then
the tune. The sound is E.PIANO 11, one of the built-in sounds, with no effects added. The mouse and the notes
follow a script.

## What has been tested

| | |
|---|---|
| Linux desktop app | Works on Ubuntu 26.10 with a real sound card |
| CLAP and VST3 on Linux | Pass clap-validator and pluginval at its highest level (10), and the VST3 plays in Carla |
| Mac app and Audio Unit | Version 0.1.2: both work on a MacBook Air M1, the Audio Unit in Logic. It passes Apple's own test (auval). The Intel half is built but not tried |
| The chords | Every set played and each chord checked by its sound. New in 0.2.0 |
| The arp | Tested note by note and to the sample, and in a pretend song. The formulas are tested for what the table says. New in 0.2.0 |
| A real MIDI keyboard | Not tried yet |
| Sending sounds to a real DX7 | Not tried yet |
| Windows app and plugins | Build on Windows at GitHub, and the VST3 passes pluginval's non-window tests there. The windows were checked in Wine, a Windows emulator. Nobody has played it on a Windows PC yet |

If you try one of these, please open an issue and say how it went.

## Install on Linux

1. Download `dexide-linux-x86_64.zip` from the [Releases page](https://github.com/IndyWH/dexide/releases) and unzip it.
2. Open a terminal in the `dexide` folder.
3. Run `./scripts/install-linux.sh`

It needs Ubuntu 24.04 or newer, or another system with glibc 2.39.

To compile it yourself, install [Rust](https://rustup.rs) and run
`sudo apt install build-essential pkg-config libasound2-dev`. Then clone this repository and run the
same script.

Everything goes into your home folder: `~/.local/bin/dexide`, `~/.clap/Dexide.clap` and
`~/.vst3/Dexide.vst3`.

## Install on Windows

1. Download `dexide-windows-x86_64.zip` from the [Releases page](https://github.com/IndyWH/dexide/releases).
2. Right-click it and choose Extract All.
3. Open the `Dexide` folder and double-click `Dexide.exe`.

Windows may say it protected your PC, because the program is not signed. Choose More info, then
Run anyway.

To use Dexide in a music program, copy `Dexide.vst3` into `C:\Program Files\Common Files\VST3`, or
`Dexide.clap` into `C:\Program Files\Common Files\CLAP`. Make the folder if it is not there.

To compile it yourself, install [Rust](https://rustup.rs) with the Visual Studio C++ build tools and run
`cargo build --release -p dexide-app -p dexide-plugin`.

## Install on a Mac

1. Download `dexide-mac.zip` from the [Releases page](https://github.com/IndyWH/dexide/releases) and
   unzip it in your Downloads folder.
2. Open Terminal and run `bash ~/Downloads/Dexide/install.sh`
3. Start Logic. Dexide is under AU Instruments, in the group Dexide.

It runs on Apple and Intel Macs with macOS 11 or newer. Dexide is not signed with a paid Apple account,
so macOS would block it. The script lifts that block for Dexide only, and copies the app and the plugins
into your own folders.

To compile it yourself, run `xcode-select --install`, install [Rust](https://rustup.rs), clone this
repository and run `./scripts/install-mac.sh`

## Playing

| | |
|---|---|
| Play notes on the desktop | `A S D F G H J K L ;` are the white keys and `W E T Y U O P` the black keys |
| Move an octave | `Z` down, `X` up |
| Softer, louder | `C` and `V` |
| Choose an operator | click it in the diagram, or press `1` to `6` |
| Change a value | drag it up or down, or turn the mouse wheel over it |
| Change it finely | hold Shift while dragging |
| Go back to the saved value | double-click |
| Follow a MIDI controller | right-click a value, then move the knob on your controller |

Orange operators are the ones you hear. Teal operators shape the sound of another operator.

## The arp

![The Arp tab](docs/arp.png)

The arp has a tab of its own. The red light on the tab switches it on. Hold a chord and it plays the notes
one after the other.

- **Pulse** holds the beat. **Beats** spreads its notes as evenly as they will go over 16 steps. A click on a
  numbered light adds a beat or takes it away.
- **Run** plays the chord notes that Pulse leaves free, in the gaps. **Shape** is the way it goes: 48 shapes,
  such as Climbing threes, Bouncing ball and Five against four. The last 16 are formulas (see below). **Density** fills more or fewer gaps. **Shift**
  slides the rhythm and leaves the order of the notes alone.
- **Colour** adds notes from outside the chord, quick repeats and octave leaps. Turn **Extra notes** up over a
  C chord and D, F, A and B come in. The window shows them in cream. **Roll again** gives new ones.
- **Time** sets the length of a step, the swing and how loosely it plays. In a music program the arp follows
  the song's tempo and bars. In the desktop app the tempo is at the top right.

Strong beats are played louder than weak ones. Extra notes come from the scale the chord belongs to, and never
fall on a beat, so the chord stays clear.

### The shapes that are formulas

Melodies that are easy to sing have a few things in common. They move mostly by small steps. A leap is
answered by steps the other way. A phrase comes back, a little changed. There is one high point. Each of
these shapes gets one or more of those from a formula.

| Shape | Formula | What you hear |
|---|---|---|
| Infinity | Per Nørgård's infinity series: a(2n) = -a(n), a(2n+1) = a(n) + 1 | Every other note, turned upside down, is the melody again |
| Tune on a tune | The number of ones in n, in binary | The tune, then the same tune one note higher |
| Beat tower | How often 2 divides n | The stronger the beat, the higher the note |
| Stepping stones | The same count for Gray's code | Every move is one step, and it ends beside where it began |
| Pink tune | Voss's dice for 1/f noise | Halfway between random and predictable, as many melodies are. Roll again gives another |
| Leap and fill | n/4 + (-n mod 4) | One leap up, then steps back down |
| Golden peak | Two parabolas that meet at 0.618 | One high point, at the golden section |
| Fibonacci | F(n), wrapped round the chord | Each number is the last two added |
| Widening steps | n(n+1)/2, wrapped round the chord | Each move is one longer than the last |
| Fifth wave | sin 2t + sin 3t | The wave of a perfect fifth, slowed down to a melody |
| Major wave | sin 4t + sin 5t + sin 6t | The wave of a major chord, slowed down to a melody |
| Paper fold | The creases of the dragon curve | Small steps that slowly wander off |
| Edge of chaos | x becomes 3.9 x (1 - x) | Jumps about, yet no chance is involved |
| Night walk | A random walk with a pull to the middle | Wanders and comes home. Roll again gives another |
| Halves of halves | n in binary, read backwards | Always the middle of the widest gap |
| Mirror tune | A tune, backwards, mirrored, and both | Bach's four ways to use one tune |

## The chords

![The Chords tab](docs/chords.png)

The Chords tab holds 16 chords and a line to put them on. In the desktop app, **Play** or the space bar starts
the line. In a music program the line follows the song. The keys are free for a tune on top.

- **Sets.** Click the name of the set to see all 26. Two are basic. Ten come from the pop charts of 1984 to
  1987, and 14 from other styles, such as jazz, bossa nova, blues, disco and baroque. The names only hint at
  the songs. Each set brings its own key, tempo and line.
- **Which chord next?** The brighter a chord, the more naturally it follows the chosen one. Home, away and
  tension say what a chord does in its key.
- **The line.** Click chords to fill it. Click one on the line to mark it, then choose another chord or length.
  Drag it to move it, or drag its right end to make it longer. There are eight parts, A to H. A music program
  can switch between them.
- **Smooth joins** moves each note as little as it can from one chord to the next, as a pianist would. Over
  the 26 sets that cuts the movement of the upper notes by more than half.
- **Use my keys** puts the chord you hold on your keyboard in place of the chosen one.
- **Keys play chords** turns 16 keys, from middle C up, into the 16 chords.
- With the **Arp** on as well, the chords go through the arp.

Your banks are in `~/.local/share/Dexide/Banks` on Linux, `%APPDATA%\Dexide\Banks` on Windows and
`~/Library/Application Support/Dexide/Banks` on a Mac.

## How close it is to Dexed

The same notes and settings were played through both programs and every sample was compared.

- 1,599 runs: each built-in sound on each of the three engines, and 1,500 runs of random playing with
  the settings moving, custom tunings and MPE
- 509,080,612 samples, all identical

`tests/reference/` holds the programs that do this.

Five things differ on purpose:

1. Dexed silences operator 6 in the saved file when you save a sound with operator 1 switched off.
   Dexide saves operator 6 as it is.
2. In Dexed, a very loud negative peak flips to a positive one, which clicks. Dexide holds it at the
   limit. None of the built-in sounds were loud enough to reach this. The comparison above switches
   this correction off so that the two can be compared.
3. In Dexed, extremely low notes from a low transpose or a custom scale can wrap round to very high
   ones. Dexide keeps them low.
4. Dexed reads a few values before it sets them, such as the starting position of the LFO, so a sound with
   a free-running LFO can begin differently each time the program starts. Dexide begins from zero. The
   comparison starts Dexed from zeroed memory.
5. A setting that changes and returns to its old value within one audio buffer is ignored.

Not carried over: projects saved by Dexed inside a music program do not open in Dexide, and Dexed's
debug window is absent. Sounds and banks do carry over, as `.syx` files.

## Speed and memory

Both programs ran as CLAP plugins in the same test host and played the same 32 sounds with 16 notes held.
The sound that came out was identical, so both did the same work.

| | Dexed | Dexide |
|---|---|---|
| Processor while playing | 1.69% of one core | **1.48%** |
| Memory, one copy | 6 MB | **4 MB** |
| Memory, nine copies | 24 MB | **6 MB** |
| Processor, window open and idle | **3.7%** | 4.9% |
| Memory, window open | **25 MB** | 106 MB |

The arp and the chords came in 0.2.0. While they are off they cost nothing that shows: 0.1.2, without them,
measured the same 1.48%. A line of chords that runs through the arp takes 1.1% of one core, sound included.

Dexide's window is larger and is drawn with the graphics card's software, which takes more memory. The test
machine had no graphics card, so the processor did that work, and the two window rows are likely to be lower
on an ordinary computer.

Measured on 25 December 2026: Dexed commit 6b85c8e and Dexide 0.2.0, both release builds, on Linux with an
Intel Xeon at 2.3 GHz, 48 kHz, 256-sample buffers, average of four runs (three for the window, two for the
memory). `tests/reference/` holds the test program.

## The code

| Folder | What it does |
|---|---|
| `crates/engine` | The sound: operators, envelopes, LFO, voices, filter, tuning, sysex, the arp and the chords. No dependencies and no unsafe code |
| `crates/core` | The parameters, banks, saved state, and the link between window and sound |
| `crates/ui` | The window, used by both the app and the plugin |
| `crates/app` | The desktop app: sound card and MIDI |
| `crates/plugin` | The CLAP, VST3 and Audio Unit plugin |

`cargo test --workspace` runs the tests. `DEXIDE_ROUNDS=100000 cargo test --release -p dexide-engine`
runs a longer random test of the engine.

## How it was made

Dexide was directed by Herath M W I Herath. The code was written by Claude, the AI
made by Anthropic, and checked sample by sample against Dexed.

## Licence and credits

Dexide is under the GNU GPL, version 3 or later (`LICENSE`), as is Dexed.

- **Dexed**: Pascal Gauthier and contributors, GPL v3. The structure, parameters, Mark I and OPL engines
  come from here
- **msfa**, the FM engine under Dexed: Raph Levien and Google, Apache 2.0 (`LICENSES/Apache-2.0.txt`).
  Changed here: translated to Rust
- **Tuning and MPE** in Dexed: the Surge Synth Team
- **Filter**: Filatov Vadim, from OB-Xd
- **OPL arithmetic**: ppplay by Steffen Ohrendorf
- **Bank compilation**: Jean-Marc Desprez
- **Sounds**: Dave Benson, Frank Carvalho, Tim Conrardy, Jack Deckard, Chris Dodunski, Tim Garrett,
  Hitaye, Stephan Ibsen, Christian Jezreel, Narfman, Godric Wilkie
- **Font**: Atkinson Hyperlegible Next, Braille Institute, SIL Open Font License (`assets/fonts/OFL.txt`)

DX7 and Yamaha are trademarks of Yamaha Corporation, which has no connection with this project.
