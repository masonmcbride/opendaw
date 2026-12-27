//! Compile a song revision once and evaluate any span of its performance.
#[cfg(any(alloy, room))]
use super::manifold::alloy::Point;
#[cfg(any(strings, alloy))]
use super::manifold::strings::{Amp, HISTORY};
use super::{
    BARS, EMPTY, Hit, Result, STEPS, Song, TRACKS, Track,
    manifold::{Articulation, RATE, Timbre},
    processor::{Bank, Processor},
    wav::write_wav,
};

#[derive(Clone, Copy)]
pub struct Instrument {
    main: Timbre,
    layer: Option<Timbre>,
    #[cfg(any(strings, alloy))]
    amp: Option<Amp>,
    interval: i8,
    sub: u8,
}
impl Instrument {
    pub fn new(t: Track) -> Self {
        let main = Timbre::new(t.sound);
        let layer = (t.layer.level != 0).then(|| Timbre::new(t.layer));
        Self::build(t, main, layer)
    }
    fn build(t: Track, main: Timbre, layer: Option<Timbre>) -> Self {
        Self {
            main,
            layer,
            #[cfg(any(strings, alloy))]
            amp: main.amp(layer.as_ref()),
            interval: t.interval,
            sub: t.sub,
        }
    }
    pub fn tail(&self) -> u32 {
        let dry = self.main.tail().max(self.layer.as_ref().map_or(0, Timbre::tail));
        #[cfg(any(strings, alloy))]
        if self.has_shared_bus() {
            return dry + HISTORY as u32;
        }
        dry
    }
    fn has_shared_bus(&self) -> bool {
        #[cfg(any(strings, alloy))]
        {
            self.amp.is_some()
        }
        #[cfg(not(any(strings, alloy)))]
        {
            false
        }
    }
    // Both held previews and arranged notes pass through the same track bus.
    // The fill callback receives a signed sample displacement for short preroll.
    fn bus(&self, output: &mut [[f64; 2]], mut fill: impl FnMut(i32, &mut [[f64; 2]])) {
        #[cfg(any(strings, alloy))]
        if let Some(amp) = self.amp {
            amp.render(output, |shift, input| fill(shift as i32 - HISTORY as i32, input));
            return;
        }
        fill(0, output);
    }
    pub(super) fn preview(&self, notes: &[Hit; 4], age: u32, gate: u32, output: &mut [[f64; 2]]) {
        self.bus(output, |shift, buf| {
            let (at, buffer) = shifted(age, shift, buf);
            for &h in notes {
                if h.len != 0 {
                    self.mix(buffer, at, gate, h);
                }
            }
        });
    }
    // Each stroke owns a gate and a release. Derive every boundary from
    // the original span so triplets cannot accumulate sample rounding errors.
    pub fn mix(&self, output: &mut [[f64; 2]], age: u32, hold: u32, h: Hit) {
        let stop = age + output.len() as u32;
        for (i, start, end) in strokes(h, hold) {
            let left = age.max(start);
            let right = stop.min(end + self.tail());
            if left >= right {
                continue;
            }
            let dst = &mut output[(left - age) as usize..(right - age) as usize];
            let v = if h.repeats == 0 {
                h.velocity
            } else {
                // Crescendo to the written velocity. Different noise per stroke.
                let weight = 68 + 32 * i / h.repeats as u32;
                ((h.velocity as u32 * weight + 50) / 100).max(1) as u8
            };
            let mut art = Articulation {
                #[cfg(room)]
                step: h.step,
                slide: h.slide,
                sub: self.sub,
                pulse: if h.repeats == 0 { 0 } else { i as u8 + 1 },
            };
            self.main.play(dst, left - start, end - start, h.key, v, art);
            if let Some(layer) = self.layer {
                let key = (h.key as i16 + self.interval as i16).clamp(0, 127) as u8;
                art.sub = 0;
                layer.play(dst, left - start, end - start, key, v, art);
            }
        }
    }
}

// A processor can ask for samples before the beginning of a note or score.
// Leave the missing prefix silent. Wrapped passes supply their own history.
pub(super) fn shifted(at: u32, shift: i32, input: &mut [[f64; 2]]) -> (u32, &mut [[f64; 2]]) {
    let begin = at as i64 + shift as i64;
    (begin.max(0) as u32, &mut input[(-begin).max(0) as usize..])
}

fn strokes(hit: Hit, hold: u32) -> impl Iterator<Item = (u32, u32, u32)> {
    let count = hit.repeats as u32 + 1;
    let edge = move |i| (hold * i + count / 2) / count;
    (0..count).map(move |i| (i, edge(i), edge(i + 1)))
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct Source {
    song: Song,
    steps: [u32; BARS * STEPS + 1],
}

#[derive(Clone, Copy)]
pub struct Plan {
    source: Source,
    pub(crate) processor: Processor,
    bank: Bank,
    #[cfg(any(desktop, test))]
    tail: u32,
    pub end: u32,     // Musical boundary where transport loops, including rests.
    pub release: u32, // End of the final sounding voice, or zero for silence.
}
impl Plan {
    pub fn compile(song: &Song) -> Self {
        Self::with_processor(song, Processor::BUILTIN)
    }
    pub fn with_processor(song: &Song, processor: Processor) -> Self {
        let (bank, tails) = processor.compile(song);
        Self::prepared(song, processor, bank, tails)
    }
    // Explicit instruments bypass the chart for either layer. This is
    // code-driven composition with the same packed bank and transport.
    #[cfg(any(alloy, room))]
    #[allow(dead_code)]
    pub fn with_points(song: &Song, patches: &[[Option<Point>; 2]; TRACKS]) -> Self {
        let (bank, tails) = super::processor::instruments(song, |i, t| {
            let [a, b] = patches[i];
            let main = Timbre::resolve(t.sound, a);
            let layer = (t.layer.level != 0).then(|| Timbre::resolve(t.layer, b));
            Instrument::build(t, main, layer)
        });
        Self::prepared(song, Processor::BUILTIN, bank, tails)
    }
    fn prepared(song: &Song, processor: Processor, bank: Bank, tails: [u32; TRACKS]) -> Self {
        let us = (60_000_000 + song.bpm as u64 / 2) / song.bpm as u64;
        let steps = core::array::from_fn(|i| ((i as u64 * us * RATE as u64 + 2_000_000) / 4_000_000) as u32);
        let end = steps[song.bars as usize * STEPS];
        let mut release = 0;
        for t in 0..song.count as usize {
            if tails[t] == 0 {
                continue;
            }
            for (bar, &p) in song.clips[t][..song.bars as usize].iter().enumerate().rev() {
                if p == EMPTY {
                    continue;
                }
                let last =
                    song.patterns[p as usize].iter().filter(|h| h.len != 0).map(|h| h.step + h.len).max();
                if let Some(step) = last {
                    release = release.max(steps[bar * STEPS + step as usize] + tails[t]);
                    break;
                }
            }
        }
        Self {
            source: Source { song: *song, steps },
            processor,
            bank,
            #[cfg(any(desktop, test))]
            tail: tails.into_iter().max().unwrap_or(0),
            end,
            release,
        }
    }
    #[cfg(any(desktop, test))]
    pub fn bar(&self, index: usize) -> u32 {
        self.source.steps[index * STEPS]
    }
    #[cfg(any(desktop, test))]
    pub fn step(&self, sample: u32) -> usize {
        self.source.step(sample)
    }
    pub fn mix(&self, offset: u32, output: &mut [[f64; 2]]) {
        self.mix_bars(0, self.source.song.bars as usize, offset, 0, output);
    }

    fn mix_bars(&self, from: usize, to: usize, offset: u32, wrapped: u32, output: &mut [[f64; 2]]) {
        self.processor.mix(&self.source, &self.bank, (from, to), offset, wrapped, output);
    }
    pub fn export(&self, write: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        write_wav(self.end.max(self.release), write, |offset, out| self.mix(offset, out))
    }
}

impl Source {
    fn step(&self, sample: u32) -> usize {
        self.steps.partition_point(|&i| i <= sample).saturating_sub(1)
    }
    // The key signal is the source's note attacks. It can be evaluated at
    // any position without running a compressor forward from the song start.
    pub(super) fn mix_bars(
        &self,
        voices: &[Option<Instrument>; TRACKS],
        from: usize,
        to: usize,
        offset: u32,
        wrapped: u32,
        output: &mut [[f64; 2]],
    ) {
        let period = self.steps[to * STEPS] - self.steps[from * STEPS];
        for pass in (0..=wrapped).rev() {
            for t in 0..self.song.count as usize {
                let Some(voice) = &voices[t] else { continue };
                let source = self.song.tracks[t].duck as usize;
                // Preserve the addition order of the linear mixer. A nonlinear
                // bus instead processes all passes together on the final pass.
                let oldest = if voice.has_shared_bus() {
                    if pass != 0 {
                        continue;
                    }
                    wrapped
                } else {
                    pass
                };
                let track = |start: u32, buf: &mut [[f64; 2]]| {
                    voice.bus(buf, |shift, input| {
                        // The same amplifier sees a previous loop's tail and the
                        // next attack. Ducking is applied to their combined output.
                        for iteration in (pass..=oldest).rev() {
                            let (at, slice) = shifted(start + iteration * period, shift, input);
                            self.mix_track(t, voice, from, to, at, slice);
                        }
                    });
                };
                if source == 0 || voices[source - 1].is_none() {
                    track(offset, output);
                    continue;
                }
                const BLOCK: usize = 384;
                for (i, dst) in output.chunks_mut(BLOCK).enumerate() {
                    let start = offset + (i * BLOCK) as u32;
                    let mut temp = [[0.; 2]; BLOCK];
                    let mut gain = [1.; BLOCK];
                    track(start, &mut temp[..dst.len()]);
                    for prev in 0..=wrapped.min(1) {
                        self.duck(source - 1, from, to, start + prev * period, &mut gain[..dst.len()]);
                    }
                    for ((frame, signal), g) in dst.iter_mut().zip(temp).zip(gain) {
                        frame[0] += signal[0] * g;
                        frame[1] += signal[1] * g;
                    }
                }
            }
        }
    }

    fn events(&self, t: usize, from: usize, to: usize, mut visit: impl FnMut(Hit, u32, u32)) {
        for b in from..to {
            let p = self.song.clips[t][b];
            if p == EMPTY {
                continue;
            }
            for &h in &self.song.patterns[p as usize] {
                if h.len == 0 {
                    continue;
                }
                let i = b * STEPS + h.step as usize;
                visit(h, self.steps[i], self.steps[i + h.len as usize]);
            }
        }
    }

    fn mix_track(
        &self,
        t: usize,
        voice: &Instrument,
        from: usize,
        to: usize,
        offset: u32,
        output: &mut [[f64; 2]],
    ) {
        let stop = offset + output.len() as u32;
        let first = self.step(offset.saturating_sub(voice.tail())) / STEPS;
        let end = self.step(stop) / STEPS + 1;
        self.events(t, from.max(first), to.min(end), |h, start, gate| {
            let left = start.max(offset);
            let right = (gate + voice.tail()).min(stop);
            if left < right {
                voice.mix(
                    &mut output[(left - offset) as usize..(right - offset) as usize],
                    left - start,
                    gate - start,
                    h,
                );
            }
        });
    }

    fn duck(&self, t: usize, from: usize, to: usize, offset: u32, gain: &mut [f64]) {
        const ATTACK: u32 = RATE / 500;
        const RECOVERY: u32 = RATE * 14 / 100;
        let stop = offset + gain.len() as u32;
        let first = self.step(offset.saturating_sub(ATTACK + RECOVERY)) / STEPS;
        let end = self.step(stop) / STEPS + 1;
        self.events(t, from.max(first), to.min(end), |h, start, gate| {
            for (_, pos, _) in strokes(h, gate - start) {
                let onset = start + pos;
                let depth = 0.79 * h.velocity as f64 / 127.;
                for time in offset.max(onset)..stop.min(onset + ATTACK + RECOVERY) {
                    let age = time - onset;
                    let x = if age < ATTACK {
                        age as f64 / ATTACK as f64
                    } else {
                        1. - (age - ATTACK) as f64 / RECOVERY as f64
                    };
                    let value = &mut gain[(time - offset) as usize];
                    *value = value.min(1. - depth * x * x * (3. - 2. * x));
                }
            }
        });
    }
}

// Transport is independent of both the window and the output device.
#[cfg(any(desktop, test))]
#[derive(Default, Clone, Copy)]
pub struct Transport {
    pub cursor: u32,
    focus: Option<(usize, usize)>,
    wrapped: u32,
}
#[cfg(any(desktop, test))]
impl Transport {
    pub fn swap_plan(&mut self, old: &Plan, new: &Plan) {
        self.cursor = (self.cursor as u64 * new.bar(1) as u64 / old.bar(1) as u64) as u32 % new.end;
        if old.end != new.end {
            self.wrapped = 0;
        }
    }
    pub fn position(&mut self, plan: &Plan, focus: Option<(usize, usize)>, seek: Option<usize>) {
        let bars = plan.source.song.bars as usize;
        let focus = focus.map(|(a, b)| {
            let first = a.min(bars - 1);
            (first, b.clamp(first + 1, bars))
        });
        if self.focus != focus || seek.is_some() {
            self.wrapped = 0;
            if let Some((first, last)) = focus {
                let bar = seek.filter(|i| (first..last).contains(i)).unwrap_or(first);
                self.cursor = plan.bar(bar);
            } else if let Some(bar) = seek {
                self.cursor = plan.bar(bar.min(bars - 1));
            }
            self.focus = focus;
        }
    }
    pub fn render(&mut self, plan: &Plan, mut out: &mut [[f64; 2]]) {
        let (first, last) = self.focus.unwrap_or((0, plan.source.song.bars as usize));
        let start = plan.bar(first);
        let end = plan.bar(last);
        if !(start..end).contains(&self.cursor) {
            self.cursor = start;
        }
        let length = end - start;
        let tail = plan.tail;
        while !out.is_empty() {
            let n = out.len().min((end - self.cursor) as usize);
            let (block, rest) = out.split_at_mut(n);
            plan.mix_bars(first, last, self.cursor, self.wrapped, block);
            out = rest;
            self.cursor += n as u32;
            if self.cursor == end {
                self.cursor = start;
                self.wrapped = (self.wrapped + 1).min(tail.div_ceil(length));
            }
        }
    }
}
