# The native engine

A producer can change a chord in bar one, hear the same edit in bar five,
then split the later occurrence and change it independently. The engine
stores the relationship that makes this possible.

## From an edit to sound

1. [Song](../src/engine/song.rs) stores tracks, patterns and a table of clip
   placements. Each placement refers to a pattern by index. Its destination
   track supplies the instrument. Empty steps take musical time.
2. [Edit](../src/engine/edit.rs) groups exchanges of musical values. A drag
   previews against the original song. On release, the engine validates
   the entire revision and keeps the previous values in reverse order.
   Applying that inverse produces the redo operation.
3. [Plan](../src/engine/plan.rs) resolves voice parameters, mute and solo
   state and step positions in samples. Each revision currently recompiles
   the complete plan outside the device callback. The song remains editable.
4. [Player](../src/desktop/audio.rs) accepts a complete plan at a buffer
   boundary. If a publish is in progress the current block uses the previous
   plan. Transport preserves musical position across tempo changes.
   For live edits the player blends the first 96 frames of the new revision
   with the old continuation to smooth the transition.
5. A voice can evaluate a slice from its age in samples. Phase and noise
   follow that age, so a seek can land in a held note or its release.
   Playback loops at the musical end and carries tails across the wrap.
   [WAV export](../src/engine/wav.rs) ends at the later of the musical
   boundary and the last sounding release.

The [instrument manifold](../src/engine/manifold.rs) represents timbre with
a point on a two-dimensional chart. Each landmark contributes a weight
proportional to `2^(-52 × squared distance)` on the unit square. Normalized
weights blend the spectral, envelope and transient components. The nearest
label only supplies a name. The [view](../src/desktop/view.rs) colors the
chart from those same weights.

Native hosts translate input into editor gestures and consume drawing
commands and stereo sample buffers. A future compatibility frontend can
map familiar actions to the same operations. A plugin host would also
need to provide transport, sample rate, timing and device buffers.

The Windows output worker queues up to six 384-frame buffers at 48 kHz.
That gives 48 ms of application buffering. Device and Bluetooth latency
are additional. The driver signals buffer completions. The worker checks
each header in queue order and refills all returned blocks before waiting.
Editor input wakes the same event for playback and audition from idle.

## Replace the processor during playback

1. Start the editor and play a loop. The built-in processor is always available.
2. Edit the synthesis or mixing code and run `./build-desktop.sh --engine`.
   Each build prints a new DLL or dylib path so the previous module can
   stay loaded during the transition.
3. Press **Ctrl+R** or **Command+R** and select that file. Use only
   modules you trust. They execute native code inside the app. Projects
   never load code automatically.
4. Press **Ctrl+Shift+R** or **Command+Shift+R** to compare with the
   built-in engine. The switch preserves edits, undo, transport and loop bounds.

The [processor interface](../src/engine/processor.rs) covers instrument
preparation, synthesis, layering, ducking, the stereo mix and auditions.
The app owns the song, timing grid, editor, output queue and project format.
Changes to those parts still require rebuilding and reopening the app.
The standalone CLI uses the processor compiled into it.

The host calls `opendaw_processor_v1` with its interface version, sample
rate and layout sizes. The module prepares its own immutable bank in
host-owned aligned storage. Bank contents must be movable and self-contained.
Keep the C layouts stable and change the interface version when semantics
or fields change, even if the sizes stay the same.

The UI checks compatibility and renders two short blocks to detect
non-finite output before publishing a plan. A failed check leaves the
previous plan active. This cannot contain a native crash or a hang.
At the next block the player evaluates the old and new continuations at
the same sample position and blends 96 frames. The UI releases the
previous module after the player acknowledges the new generation.
The current synth reconstructs voices from note age. Processors with
private mutable delay lines would need a separate state transfer contract.

## Timing and expression

A chord edit expands intervals into ordinary notes with a single undo
group. Each note stores a signed slide and a count of extra attacks.
Subdivisions round absolute boundaries within the note so the final
gate still ends at the written time. The oscillator integrates a smooth
frequency ramp analytically. A partial render recovers the same phase
without replaying the start of the note.

The sub blend replaces a fraction of the main voice with a centered
fundamental and level-dependent harmonics. Ducking uses the selected
track's note attacks as triggers, including subdivisions. The 2 ms attack
and 140 ms recovery depend on note velocity, independently of the trigger
track's fader. Muted or solo-excluded tracks supply no triggers. The same
envelope applies to releases carried across a loop boundary.

## Render and test

From the repository root, use Rust 1.90.0 in WSL, Linux or macOS.

```sh
mkdir -p build
rustc +1.90.0 --edition 2024 -Dwarnings --test src/main.rs -o build/tests
./build/tests
rustc +1.90.0 --edition 2024 -Dwarnings -C opt-level=s -C lto -C panic=abort src/main.rs -o build/opendaw
./build/opendaw < examples/glass-current-live.odaw > build/glass-current-live.wav
./build/opendaw < examples/after-hours.od > build/after-hours.wav
./build/opendaw < examples/groove.od > build/groove.wav
```

The desktop build also accepts `OUT_DIR` to put its output elsewhere.
`./build-desktop.sh --ir` emits target-specific LLVM IR alongside the
executable. Share the source to rebuild on another machine and the
`.odaw` file to continue a session. System math libraries may round
the last bits of rendered samples differently.

## Project and score formats

**ODAW** is the editable project format. The versioned, fixed-size encoding
writes musical fields explicitly, independent of pointer size and struct
padding. Both desktop hosts and the CLI decode the same bytes.
Versions 1 and 2 store eight track slots. Version 2 adds sub blend and
duck source per track, then slide and repeat count per note. Version 3
stores 18 slots and uses bit 2 of each track's flags to mark an unassigned
row below the last occupied row. This keeps track numbers stable even if
you assign row 18 first. The writer uses version 3 for gaps or tracks
above eight. Otherwise it uses version 1 when all four extra fields are
zero and version 2 when any are set.

**OD1** is a text performance with absolute tick positions. It preserves
tempo changes and individual note timing. Pattern links, layers and edit
history cannot be recovered from a flat performance. The desktop loads
`.odaw` projects. The CLI also reads OD1 and Standard MIDI.

```text
OD1 960
tempo 0 500000       # tick, microseconds per quarter note
sound 0 432 455 57 0 50 62
0 960 0 0 69 100     # start, duration, track, channel, key, velocity
end 1920             # keep one beat of rest
```

The first line gives ticks per quarter. Tracks and channels start at zero.
The optional sound row contains track, x, y, level, pan, tone and decay.
Coordinates span 0–1000, pan spans −100 to 100 and the other controls span
0–100. Tracks with no sound row use the moving bass synth heard in
[Groove](../examples/groove.od).

```sh
./build/opendaw --score < song.mid > build/song.od
./build/opendaw < build/song.od > build/song.wav
```

The [score reader](../src/engine/score.rs) handles MIDI formats 0 and 1
with metrical timing. It keeps tempo changes, note lengths, velocities,
tracks, channels and trailing silence. Program changes, controllers
including sustain, and pitch bends are skipped. Keep the source session.
The CLI accepts up to 384 KiB of input, 8,192 notes and 256 tempo changes.

## Musical constraints to carry forward

The original *Glass Current* motif spans 7,680 ticks but the last note ends
at 7,555. Inferring the loop period from the last note starts each repeat
125 ticks early. Keep source duration, placement duration and release time
separate when introducing variable-length phrases.

The earlier engine also showed that indexing noise by row number changes
a sound when unrelated events are reordered. Future variation should use
stable event and placement identities. Incremental compilation should
produce the same audio as rebuilding the plan. Stateful effects will need
explicit seek behavior such as checkpoints or deterministic preroll.
