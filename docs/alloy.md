# Alloy

Alloy is a loadable instrument engine. It gives the Pluck region an electric guitar attack,
a moving second course and a shared overdriven amp. It also models bass, harp and struck
metal. Keep the engine alongside the song. The project stores the score and map controls.
The session chooses the processor.

## Listen

Build with `./build-desktop.sh --engine alloy`. Use **Ctrl+R** to select the printed
module, **Ctrl+O** to open a project and **Space** to play. Use **Command** on the Mac.
You can load [Wire](wire.md) with **Ctrl+R** during a loop. **Ctrl+Shift+R** selects the
built-in engine. Preview and project export follow the loaded engine.

Open [Bent Pins](../examples/bent-pins.odaw) for the original 16-bar arrangement.
In [False Harmonics](../examples/false-harmonics.odaw), loop bars 1–4 and solo rows 7
and 8. Listen for how a new attack cuts through a ringing note. Then clear solo and
try bars 9–12 for the tight rhythm part, 13–16 for the extra octave and 17–20 for both
guitars against drums. The scores run at 172 BPM. The first full chord section starts
about 11.16 seconds in.

[Instruments](../examples/instruments.odaw) gives each sound one bar at 120 BPM.
The first and fourth bars use the same notes. The final two use the same strokes.
Tone and Decay start at 50. The existing desktop displays its original nine labels,
so use the rows or coordinates for the two new positions.

| Bar | Time | Sound | X | Y |
| --- | --- | --- | --- | --- |
| 1 | 0 s | Pluck guitar | 692 | 500 |
| 2 | 2 s | Lead rhythm guitar | 466 | 168 |
| 3 | 4 s | Bass | 118 | 545 |
| 4 | 6 s | Harp | 275 | 353 |
| 5 | 8 s | Cowbell | 946 | 486 |
| 6 | 10 s | Hi-hats | 855 | 790 |

Near the center of a region, X moves the pickup and Y changes the body response.
Tone moves the contact point and varies hardness and electric drive. Decay controls
loss, upper harmonic damping and release. Lower Decay and short gates give a muted
stroke. Toward Bell from Pluck, the octave course swells after the strike.

## What an instrument is

A [Point](../src/engine/alloy.rs) contains sixteen normalized coordinates. Its
continuous domain is the unit box with corners. The implementation stores f32 values.
`with` replaces one coordinate and `toward` interpolates two points component by
component before synthesis. Both reject nonfinite and out-of-range input.
The two-dimensional map plus Tone and Decay selects a subset of this space.
Outside the resonator regions Alloy blends back into the original keyboard, pad
and drum model.

| Stage | Coordinates | Consequence |
| --- | --- | --- |
| Excitation | Contact, Hardness, Scrape, Noise | Strike position, bandwidth, brief pick noise and sustained noisy excitation |
| Modes | Stiffness, Metal, Register | Harmonic stretch, interpolation toward plate ratios and amount of key tracking |
| Decay | Loss, Damping, Release | Common decay, additional loss increasing with mode index squared, and fade after note-off |
| Observation | Pickup, Body | Position along the string and frequency response |
| Movement | Motion, Double, Octave | Tuning drift, staggered second course with early reflection, and octave bloom |
| Track | Drive | Shared preamp gain and wet fraction for the notes and both layers of a track |

For example, a Rust composition can override row 7 of an existing song.

```rust
use engine::{Plan, TRACKS, manifold::alloy::{Point, Axis}};

let mut patches = [[None; 2]; TRACKS];
let instrument = Point::GUITAR.toward(Point::HARP, 0.28).unwrap()
    .with(Axis::Drive, 0.42).unwrap()
    .with(Axis::Motion, 0.70).unwrap();
patches[6][0] = Some(instrument);
let plan = Plan::with_points(&song, &patches);
```

The two entries per track are the main and optional layer. An explicit point replaces
X, Y, Tone and Decay while keeping level and pan. The main instrument supplies the
amp for the pair. `None` uses the chart. This API is for code-driven plans. Arbitrary
point overrides have no desktop editor or project encoding yet. Keep the code with
the song if you use them. The example projects here use only saved map controls.

## Synthesis and geometry

For mode n from 1 to 24 the frequency ratio is

    rₙ = (1 − m) n √((1 + B n²)/(1 + B)) + m Pₙ

Here m is Metal, B is the positive stiffness coefficient and P is a strictly increasing
table of designed plate ratios starting at 1. Both terms preserve the first mode.
Register interpolates pitches in octaves toward an upper band with 8% keyboard
tracking. Higher modes taper out before Nyquist using the greater pitch of a slide.
The initial string coefficient includes both the pick and pickup nodes. A transient
boost emphasizes the bridge. Each mode has amplitude decay proportional to
`2^(−(loss + damping × n²)t)` before note-off.

The delayed course enters after 739 frames, followed by a room reflection
of the original attack at 1,963 frames. Both evaluate the note's integrated phase
at their own ages. The nonlinear stage sums concurrent notes, upsamples to 96 kHz,
saturates and filters through a short speaker response. It reconstructs 77 input
frames of history per block. A seek can evaluate this response directly from the
score. The room model has one reflection. There is no full reverb or fretting hand.

A useful check is whether small parameter changes produce distinct audio changes.
The [probe](../examples/alloy-probe.rs) renders a soft low note, a hard high note
and a chord. Each gesture yields stereo autocorrelations at 14 lags in 32 time
windows, normalized by its total energy. Concatenating them gives a response F.
With J the finite-difference Jacobian of F, a local squared distance is

    ‖J Δθ‖² = Δθᵀ Jᵀ J Δθ.

This form is positive semidefinite. It can lose rank. A pivoted Gram-Schmidt check
stops when the largest residual column norm is at most one millionth of the first.
Boundary coordinates use one-sided differences.

| Position | Pivots at h = 0.0001 | Pivots at h = 0.00005 |
| --- | --- | --- |
| Pluck guitar | 16 | 16 |
| 20% along the guitar to cowbell segment | 16 | 16 |
| Cowbell | 15 | 14 |

At the pure plate endpoint, m = 1 removes stiffness completely. At zero drive the
wet fraction grows quadratically, so the first derivative also vanishes. A finite
step can still register above the threshold. The guitar results show local numerical
sensitivity for these probes. Perceived similarity and equal spacing by ear remain
untested. A straight line through parameter space can sound uneven.

## Reproduce

```sh
out=$(mktemp -d)
rustc +1.90.0 --edition 2024 --cfg alloy -Dwarnings --test src/main.rs -o "$out/tests"
"$out/tests"
rustc +1.90.0 --edition 2024 --cfg alloy -Dwarnings -O -C lto -C panic=abort src/main.rs -o "$out/render"
"$out/render" < examples/false-harmonics.odaw > "$out/alloy.wav"
rustc +1.90.0 --edition 2024 --cfg alloy --cfg desktop -O examples/alloy-probe.rs -o "$out/probe"
"$out/probe"
```
