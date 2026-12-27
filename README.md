# OpenDAW

**Open [OpenDAW.html](OpenDAW.html) in a browser and press Space.** The studio
runs offline, including synthesis and export. The HTML file contains the
entire app. You can move it to another machine without installing Rust.
On macOS you can also run `open OpenDAW.html`.

## Make a loop

1. Start with [After Hours](after-hours.od), or click the project name and
   choose **New project**. **Add track** creates an empty part.
2. Drag on **Instrument manifold** to audition sounds. Click a name to jump
   to its center. Arrow keys move the point when the map has focus. Hold
   Shift to move in finer steps. Adjust tone, decay, pan and volume.
3. In **Pattern**, click cells to toggle notes or drag horizontally to sustain
   them. Stack notes for chords. Changing the scale or octave changes which
   pitches are visible. It leaves existing notes in place.
4. In **Beats**, tap or paint hits and drag the bars below them to adjust
   velocity. Both views edit the same notes. Toggling off a hit removes every
   note starting at that step, including chords.
5. Use **+** beside the bar number to copy the current bar across every track
   and edit the copy. **−** removes the current bar. Loop up to four bars.
   Use **M** to mute a track or **S** to solo it. Undo with ⌘Z or Ctrl+Z.
6. Choose **Export → Stereo WAV** to render the mix. Use **Save project**
   (⌘S or Ctrl+S) to download an editable `.od`, then **Open project** under
   the project name to return to it. The studio tries to restore the last
   session from browser storage. Save a file before moving the app, switching
   browsers or clearing storage.

The editor supports up to 32 tracks, 8,192 notes, one tempo from 40 to
240 BPM, and 16 sixteenth notes per bar. Native commercial DAW sessions,
recorded audio and plug-ins remain outside this prototype.

## How the manifold works

The goal is a space where distance reflects differences people hear. This
first chart has nine hand-placed landmarks. Each contributes a weight
proportional to `2^(-52 × squared distance)` on the unit square. Normalizing
the weights lets the spectrum, envelope, stereo width, transients and noise
vary together across a region. The map colors use those weights. The contour
lines are visual guides. The nearest label never switches the audio engine.

The chart covers synthesized sounds. It does not yet locate arbitrary
recordings or predict listener judgments. Tests check changes in the weights
across the chart and compare waveform differences at fixed pitch. Those
checks are only a first approximation to perceived similarity.

The native CLI and browser compile the same `manifold.rs`. The browser
uses WebAssembly to generate notes and Web Audio to schedule them. JavaScript
maintains the editor state, a cache of up to 48 playback buffers and a
temporary mix buffer during WAV export.

## Rebuild the studio

The included HTML is ready to open. After editing `studio/`, `manifold.rs`
or `after-hours.od`, rebuild with the WebAssembly target for Rust.

```sh
rustup target add wasm32-unknown-unknown
./build-studio.sh
```

## Run the native renderer

Run these commands from the repository root on macOS with Rust installed.
The temporary directory keeps each render separate.

```sh
out=$(mktemp -d)
rustc --edition 2024 -C opt-level=s -C lto -C panic=abort opendaw.rs -o "$out/opendaw"
"$out/opendaw" < groove.od > "$out/groove.wav"
"$out/opendaw" < after-hours.od > "$out/after-hours.wav"
afplay "$out/groove.wav"
```

`groove.od` uses the 128 BPM bass line from the Python panning experiment.
The synth keeps the fundamental centered and moves the upper harmonics across
the stereo field. The output is 48 kHz, 32-bit float with a 100 ms release.
Dense mixes can exceed full scale. Lower the gain before fixed-point export.

## Import MIDI with the CLI

Export a Standard MIDI file from your DAW. Keep the original session.
Replace `song.mid` with the path to your export.

```sh
"$out/opendaw" --score < song.mid > "$out/song.od"
"${EDITOR:-vi}" "$out/song.od"
"$out/opendaw" < "$out/song.od" > "$out/song.wav"
```

You can also render the MIDI file directly by omitting `--score`.
The importer reads formats 0 and 1 with ticks per quarter note. It preserves
tempo changes, note positions, lengths, track and channel numbers, pitch,
velocity and trailing silence. Tracks without a sound row use the original
synth. Program changes,
controllers (including sustain), bends and other MIDI data are skipped.
The browser editor opens its own fixed-grid OD1 projects. MIDI scores with
arbitrary timing, channels or tempo changes need the native renderer.

## Edit an OD1 score

The first line gives the resolution in ticks per quarter note. At 960 ticks
per quarter, a sixteenth note lasts 240 ticks. Lines may include `#` comments.

```text
OD1 960
tempo 0 500000       # tick and microseconds per quarter note (120 BPM)
0 960 0 0 69 100     # start, length, track, channel, MIDI key, velocity
end 1920             # optional minimum end tick, including any rest
```

The default tempo is 120 BPM. Divide 60,000,000 by BPM to get microseconds
per quarter. Track and channel numbers start at zero. Keys range from 0 to
127 and velocities from 1 to 127. All starts are absolute.

Add an optional `sound` row for each track that uses the manifold.

```text
sound 0 432 455 57 0 50 62
# track, x, y, level, pan, tone, decay
```

Both coordinates range from 0 to 1000, measured rightward and downward.
Pan runs from −100 to 100. Level, tone and decay run from 0 to 100.
The studio writes the audible level after master gain, mute and solo. Its
`# studio` comment preserves names, individual faders and editor settings.
The CLI ignores comments, so keep the original file when using `--score`.

## Check the build

```sh
rustc --edition 2024 --test opendaw.rs -o "$out/tests"
"$out/tests"
wc -l *.rs studio/* build-studio.sh OpenDAW.html
otool -L "$out/opendaw"
nm -u "$out/opendaw"
```

The rewrite has a budget of fewer than 10,000 source lines. The count above
includes tests and counts the generated HTML again. The native executable
uses Rust's compiler-supplied
`core` and macOS's built-in `libSystem`, with no Cargo packages or heap
allocator. Only the test harness uses Rust `std`. The Python experiments and
their packages are independent of the Rust build.

Fixed buffers currently allow 384 KiB of input, 8,192 notes and 256 tempo
changes. The engine mixes 1,024 frames at a time in double precision.
