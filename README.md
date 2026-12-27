# OpenDAW

A native music workstation built around one editable song. Arrange linked
patterns, shape a sound by moving through a map of instruments, and hear
each change while the song plays. The desktop editor and command-line
renderer share a Rust engine.

[Play a song](#play-a-song) · [Editor guide](docs/editor.md) · [Engine and file formats](docs/engine.md)

![Desktop layout for Glass Current with a two-bar loop and bass slides](docs/desktop.png)

## Play a song

Build from the repository root with Rust 1.90.0. If you use rustup, install
the compiler once with `rustup toolchain install 1.90.0 --profile minimal`.
The build calls `rustc` directly and uses the operating system's native APIs.

**Windows x64** · Run in WSL or Git Bash. The first command installs the
Windows target once.

```sh
rustup target add --toolchain 1.90.0 x86_64-pc-windows-msvc
./build-desktop.sh
./build/OpenDAW.exe
```

**Apple Silicon** · Install Apple's Command Line Tools. The script builds
a locally signed arm64 app. The Mac host awaits its first run on hardware.

```sh
./build-desktop.sh
open build/OpenDAW.app
```

Press **Space** to play *After Hours*. Choose **File → Open** and select
[Glass Current Live](examples/glass-current-live.odaw) for a six-track
arrangement at 142 BPM. Use **File → Save as** to keep your own version.

Drag across bar numbers **3–4** while the song plays. Select track 6
and try the **Sub blend** slider. **Duck from** is set to track 3 so the bass
makes room for the kick. Press **L** to hear the whole arrangement again.

Try changing the pad chord in bar 1. Bar 5 uses the same pattern. Undo,
select bar 5 and choose **Make unique** to write a different ending there.

The app includes its own audio processor. To try changes to the synth or
mix while a song plays, run `./build-desktop.sh --engine` and use
**File → Load engine** to select the new module. See the
[live engine guide](docs/engine.md#replace-the-processor-during-playback).

For [Room](docs/room.md), run `./build-desktop.sh --engine room` and
load the module with **Ctrl+R**. Open [Bent Pins](examples/bent-pins.odaw)
to hear recorded steel strings, bass and acoustic drums. The optional
module contains its [184 recordings](assets/room/README.md).

For **Wire**, the optional string processor, run
`./build-desktop.sh --engine strings`. Load the module it prints and open
[False Harmonics](examples/false-harmonics.odaw) to try the three
[string sounds](docs/wire.md) in a 24-bar arrangement.

For [Alloy](docs/alloy.md), run `./build-desktop.sh --engine alloy`. Load
it with **Ctrl+R** and open [Instruments](examples/instruments.odaw) to
hear two electric guitars, bass, harp, cowbell and hats in twelve seconds.
The [acoustic probe](examples/alloy-probe.rs) exercises the sixteen
instrument coordinates directly.

## What works today

The prototype supports 18 independent instrument tracks, two synth voices per track, eight
one-bar patterns per track, 96 notes per pattern and 128 bars. It uses a
16-step grid in 4/4 with one tempo from 40 to 240 BPM. Each note can
slide up to two octaves and play up to eight evenly spaced attacks. Save editable
`.odaw` projects or export 48 kHz stereo float WAV files.

The [engine](src/engine/) owns the music, reversible edits and playback
plans. The [desktop](src/desktop/) handles gestures, drawing and devices.
The [CLI](src/cli.rs) renders projects, text scores and MIDI without opening
a window. See [build and test commands](docs/engine.md#render-and-test).

Recording, sample playback, automation lanes and general effects routing
are still ahead. The native source budget is 10,000 lines including tests.
