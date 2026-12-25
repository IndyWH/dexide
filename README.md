# Dexide

A six-operator FM synthesizer in Rust. It is a rewrite of [Dexed](https://github.com/asb2m10/dexed),
which models the Yamaha DX7 of 1983.

![The Dexide window](docs/dexide.png)

- **The same sound.** 509,080,612 samples were compared with Dexed. Every one matched.
- **Light.** 16 held notes take under 2% of one processor core. Nine copies in one song take 7 MB of memory.
- **A panel you can read.** Orange operators are the ones you hear. Teal operators shape them. You see all
  six and edit one at a time.
- **1,056 sounds included**, and it opens the `.syx` banks that DX7 players have shared for 40 years.
- **Free and open**, for Linux, Windows and Mac.

It runs in three ways:

- on its own, as a desktop app on Linux, Windows and macOS
- as a CLAP or VST3 plugin in a music program
- as an Audio Unit in Logic on a Mac

It loads and saves the same `.syx` files as Dexed and the DX7, and it comes with the 33 banks
(1,056 sounds) that Dexed carries.

## What has been tested

| | |
|---|---|
| Linux desktop app | Works on Ubuntu 26.10 with a real sound card |
| CLAP and VST3 on Linux | Pass clap-validator and pluginval at its highest level (10), and the VST3 plays in Carla |
| Mac app and Audio Unit | Build on a Mac at GitHub, and the Audio Unit passes Apple's own test (auval). Nobody has played it in Logic yet |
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
| Processor while playing | 2.20% of one core | **1.89%** |
| Memory, one copy | 8 MB | **5 MB** |
| Memory, nine copies | 26 MB | **7 MB** |
| Processor, window open and idle | 7.8% | 7.5% |
| Memory, window open | **25 MB** | 104 MB |

Dexide draws its window through the graphics card's software, which takes more memory. The test machine had
no graphics card, so the two window rows are likely to be lower on an ordinary computer.

Measured on 25 December 2026: Dexed commit 6b85c8e and Dexide 0.1.2, both release builds, on Linux with an
Intel Xeon at 2.1 GHz, 48 kHz, 256-sample buffers, average of four runs. `tests/reference/` holds the
test program.

## The code

| Folder | What it does |
|---|---|
| `crates/engine` | The sound: operators, envelopes, LFO, voices, filter, tuning, sysex. No dependencies and no unsafe code |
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
