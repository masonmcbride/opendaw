//! Synthesis across a continuous chart of nine timbral landmarks.
use core::f64::consts::TAU;
#[cfg(any(alloy, room))]
#[path = "alloy.rs"]
pub mod alloy;
#[cfg(alloy)]
#[path = "modes.rs"]
mod modes;
#[cfg(room)]
#[path = "room.rs"]
pub(crate) mod room;
#[cfg(any(strings, alloy))]
#[path = "strings.rs"]
pub(super) mod strings;
#[cfg(strings)]
#[path = "wire.rs"]
mod wire;

pub const RATE: u32 = 48_000;
const HZ: f64 = RATE as f64;

// Pad, lead, bell, bass, keys, pluck, kick, snare, hats. Each landmark has
// overlapping influence. The closest label is never used to choose the synth.
pub const CENTERS: [(u16, u16); 9] = [
    (145, 208),
    (466, 168),
    (831, 204),
    (118, 545),
    (404, 473),
    (692, 500),
    (242, 820),
    (528, 809),
    (855, 790),
];

#[derive(Clone, Copy, Default, Debug, PartialEq)]
#[repr(C)]
pub struct Sound {
    pub track: u16,
    pub x: u16,
    pub y: u16,
    pub level: u8,
    pub pan: i8,
    pub tone: u8,
    pub decay: u8,
}

impl Sound {
    pub fn valid(self) -> bool {
        self.x <= 1000
            && self.y <= 1000
            && self.level <= 100
            && (-100..=100).contains(&self.pan)
            && self.tone <= 100
            && self.decay <= 100
    }
}

#[cfg_attr(windows, link(name = "ucrtbase", kind = "raw-dylib"))]
unsafe extern "C" {
    fn sin(x: f64) -> f64;
    fn exp2(x: f64) -> f64;
}

fn sine(cycles: f64) -> f64 {
    unsafe { sin(cycles * TAU) }
}
fn power(x: f64) -> f64 {
    unsafe { exp2(x) }
}

#[cfg(any(strings, alloy, room))]
pub(super) fn smooth(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub fn field(x: f64, y: f64) -> [f64; 9] {
    let w = CENTERS.map(|(u, v)| {
        let dx = x - f64::from(u);
        let dy = y - f64::from(v);
        power(-0.000052 * (dx * dx + dy * dy))
    });
    let sum: f64 = w.iter().sum();
    w.map(|v| v / sum)
}

#[derive(Clone, Copy, Default)]
pub struct Timbre {
    #[cfg(strings)]
    strings: wire::Shape,
    #[cfg(any(alloy, room))]
    patch: alloy::Patch,
    #[cfg(room)]
    captures: [f32; 6],
    mix: [f64; 9],
    attack: f64,
    length: f64,
    color: f64,
    gain: [f64; 2],
    center: f64,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Articulation {
    pub slide: i8,
    pub sub: u8,
    pub pulse: u8,
    #[cfg(room)]
    pub step: u8,
}

impl Timbre {
    pub fn new(s: Sound) -> Self {
        let mix = field(s.x as f64, s.y as f64);
        #[cfg(any(alloy, room))]
        let patch = alloy::Patch::map(s, &mix);
        let attack = 0.001 + 0.095 * mix[0] + 0.007 * mix[1] + 0.002 * mix[3];
        #[cfg(any(alloy, room))]
        let attack = patch.attack(attack);
        let pan = s.pan as f64 * 0.00125;
        let gain = 0.46 * s.level as f64 / 100.0;
        let length = power((s.decay as f64 - 50.0) / 32.0);
        Self {
            #[cfg(strings)]
            strings: wire::Shape::new(s, &mix),
            #[cfg(any(alloy, room))]
            patch,
            #[cfg(room)]
            captures: room::affinities(patch.point),
            mix,
            attack,
            length,
            color: power((s.tone as f64 - 50.0) / 42.0),
            gain: [gain * sine(0.125 - pan), gain * sine(0.125 + pan)],
            center: gain * core::f64::consts::FRAC_1_SQRT_2,
        }
    }

    #[cfg(any(alloy, room))]
    pub(super) fn resolve(s: Sound, point: Option<alloy::Point>) -> Self {
        let Some(point) = point else { return Self::new(s) };
        let patch = alloy::Patch { point, weight: 1. };
        Self {
            patch,
            #[cfg(room)]
            captures: room::affinities(patch.point),
            attack: patch.attack(0.),
            mix: [0.; 9],
            ..Self::new(Sound { level: s.level, pan: s.pan, tone: 50, decay: 50, ..Sound::default() })
        }
    }

    pub fn tail(&self) -> u32 {
        let dry = (0.14 + 0.22 * self.mix[0] + 0.14 * self.mix[2]) * self.length;
        #[cfg(any(alloy, room))]
        let dry = self.patch.tail(dry);
        #[cfg(room)]
        let dry = self.recorded_tail(dry);
        (dry * HZ) as u32
    }

    #[cfg(any(strings, alloy))]
    pub(super) fn amp(&self, layer: Option<&Self>) -> Option<strings::Amp> {
        let mut gain = self.gain;
        if let Some(second) = layer {
            for (g, add) in gain.iter_mut().zip(second.gain) {
                *g += add;
            }
        }
        #[cfg(alloy)]
        return self.patch.amp(gain);
        #[cfg(strings)]
        self.strings.amp(gain, self.mix[1])
    }

    // The time origin is the start of the note. Absolute phase and indexed
    // noise make any slice reproducible, even across different block sizes.
    #[cfg(test)]
    pub fn mix(&self, block: &mut [[f64; 2]], age: u32, hold: u32, key: u8, velocity: u8) {
        self.play(block, age, hold, key, velocity, Articulation::default());
    }

    pub(super) fn play(
        &self,
        block: &mut [[f64; 2]],
        age: u32,
        hold: u32,
        key: u8,
        velocity: u8,
        art: Articulation,
    ) {
        #[cfg(room)]
        {
            self.recorded(block, age, hold, key, velocity, art);
            if art.sub == 0 {
                return;
            }
        }
        let [pad, lead, bell, bass, keys, pluck, kick, snare, hats] = self.mix;
        let freq = 440.0 * power((key as f64 - 69.0) / 12.0);
        let drum = 52.0 * power((key as f64 - 36.0) / 48.0);
        let pitch = freq / HZ;
        let dest = (key as i16 + art.slide as i16).clamp(0, 127);
        let end_pitch = pitch * power((dest - key as i16) as f64 / 12.);
        let peak_pitch = pitch.max(end_pitch);
        let sub = art.sub as f64 * 0.01;
        let tail = self.tail().max(1) as f64;
        let level = velocity as f64 / 127.0;
        let bright = self.color * (0.55 + 0.45 * level);
        let allowed = |ratio: f64| ((0.49 - peak_pitch * ratio) * 22.0).clamp(0.0, 1.0);
        let (h2, h3, h4, h6) = (allowed(2.0), allowed(3.0), allowed(4.19), allowed(6.13));
        let seed = (art.pulse as u32).wrapping_mul(0x9e3779b9);
        #[cfg(strings)]
        let strike = self.strings.strike(peak_pitch, pitch, level, hold, self.length, art.pulse);
        #[cfg(alloy)]
        let modes = self.patch.strike(key, dest as u8, level, hold, art.pulse);
        let mut prev = noise(age.wrapping_add(seed).wrapping_sub(1));
        for (i, lr) in block.iter_mut().enumerate() {
            let sample = age + i as u32;
            let t = sample as f64 / HZ;
            let u = t / self.length;
            let attack = (t / self.attack).min(1.0);
            let release = 1.0 - (sample.saturating_sub(hold) as f64 / tail).min(1.0);
            let env = level * attack * (2.0 - attack) * release * release;

            #[cfg(alloy)]
            if self.patch.weight == 1. && art.sub == 0 {
                let (mid, side) = modes.as_ref().unwrap().sample(sample);
                lr[0] += env * (mid + side) * self.gain[0];
                lr[1] += env * (mid - side) * self.gain[1];
                continue;
            }

            // A common phase keeps adjacent harmonic spectra coherent.
            let phase = if art.slide == 0 {
                pitch * sample as f64
            } else {
                slide_phase(pitch, end_pitch, sample as f64, hold)
            };
            let a = sine(phase);
            let b = sine(2.0 * phase) * h2;
            let c = a * (3.0 - 4.0 * a * a) * h3;
            let shimmer = sine(phase * 1.005) * allowed(1.005);
            let soft = power(-2.7 * u);
            let snap = power(-13.0 * u);
            let lead_body = lead * (0.76 * a + bright * (0.36 * b + 0.32 * c));
            let pluck_body = pluck * power(-7.0 * u) * (a + bright * (0.48 * b + 0.32 * c));
            let mut body = bass * (1.12 * a + bright * (0.24 * b + 0.10 * c))
                + pad * (0.58 * a + 0.42 * shimmer + bright * 0.20 * c)
                + lead_body
                + keys * (soft * (0.90 * a + 0.17 * shimmer) + bright * snap * (0.44 * b + 0.16 * c))
                + pluck_body;
            #[cfg(strings)]
            if let Some(ref string) = strike {
                let old = lead_body + pluck_body;
                let picked = string.sample(sample, phase, t, u);
                body += self.strings.blend * ((lead + 0.82 * pluck) * picked - old);
            }
            body += bell
                * power(-1.9 * u)
                * (0.72 * a
                    + bright * soft * (0.41 * sine(phase * 4.19) * h4 + 0.27 * sine(phase * 6.13) * h6));

            // Integrate a falling kick frequency. The two noise bands share
            // one source so snare-to-hat motion changes texture continuously.
            let n = noise(sample.wrapping_add(seed));
            let high = (n - prev) * 0.72;
            prev = n;
            let hit = sine(drum * t + 2.7 * (1.0 - power(-77.0 * t)));
            let hat = if art.pulse == 0 {
                high * 0.92
            } else {
                // Short, inharmonic metal partials over a different noise slice per stroke.
                let metal = sine(6341. * t) + sine(8983. * t) + sine(11497. * t);
                high * 0.80 + metal * 0.12 * power(-26. * u)
            };
            body += kick * (1.44 * hit * power(-8.0 * u) + bright * 0.19 * high * power(-310.0 * u))
                + snare
                    * (0.65 * sine(drum * t * 3.6) + bright * (0.76 * n + 0.30 * high))
                    * power(-18.0 * u)
                + hats * bright * hat * power(-42.0 * u);
            let width = (shimmer - a) * (0.21 * pad + 0.10 * keys * soft + 0.07 * lead);
            #[cfg(alloy)]
            let (body, width) = if let Some(modes) = &modes {
                let (mid, side) = modes.sample(sample);
                let mix = self.patch.weight as f64;
                (body + mix * (mid - body), width + mix * (side - width))
            } else {
                (body, width)
            };
            let center = if art.sub == 0 {
                0.
            } else {
                // Center the fundamental even if the main patch is panned. Tone
                // brings out harmonics for speakers that lose the fundamental.
                let punch = power(-21. * u);
                let harmonics = (0.11 + 0.20 * punch) * b + (0.07 + 0.12 * punch) * c;
                let amplitude = (t * 340.).min(1.) * power(-0.82 * u) * release * release;
                sub * amplitude * self.center * level * (1.16 * a + bright * harmonics)
            };
            // Room has already mixed its recorded voices above. The explicit
            // sub layer stays centered and uses the same oscillator in every engine.
            let dry = if cfg!(room) { 0. } else { (1. - sub) * env };
            lr[0] += dry * (body + width) * self.gain[0] + center;
            lr[1] += dry * (body - width) * self.gain[1] + center;
        }
    }
}

// Integral of a smoothstep frequency ramp through the second half of the
// gate. The release continues at the destination frequency with the same phase.
fn slide_phase(start: f64, end: f64, age: f64, hold: u32) -> f64 {
    let width = (hold.max(1) as f64) * 0.5;
    let x = (age - width).max(0.);
    let u = (x / width).min(1.);
    let integral = width * u * u * u * (1. - 0.5 * u) + (x - width).max(0.);
    start * age + (end - start) * integral
}

fn noise(mut x: u32) -> f64 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f64 / 2147483648.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(x: u16, y: u16) -> Vec<[f64; 2]> {
        let mut audio = vec![[0.0; 2]; 8192];
        let patch = Sound { x, y, level: 80, tone: 50, decay: 50, ..Sound::default() };
        Timbre::new(patch).mix(&mut audio, 0, 6000, 60, 110);
        audio
    }

    #[test]
    fn continuous_across_region_boundaries() {
        // Cross the whole chart, including all nearest-label boundaries.
        for y in (0..=1000).step_by(50) {
            for x in (0..=1000).step_by(10) {
                let w = field(x as f64, y as f64);
                let next = field(x as f64 + 1.0, y as f64);
                assert!((w.iter().sum::<f64>() - 1.0).abs() < 1e-12);
                for i in 0..9 {
                    assert!(w[i] > 0.0 && (w[i] - next[i]).abs() < 0.01);
                }
            }
        }
    }

    #[test]
    fn close_points_give_similar_renders_at_fixed_pitch() {
        let distance = |a: &[[f64; 2]], b: &[[f64; 2]]| {
            a.iter().flatten().zip(b.iter().flatten()).map(|(v, w)| (v - w) * (v - w)).sum::<f64>()
        };
        for (i, (x, y)) in CENTERS.iter().copied().enumerate() {
            let a = render(x, y);
            let b = render(x + 5, y + 5);
            let (u, v) = CENTERS[(i + 1) % 9];
            let far = render(u, v);
            assert!(a.iter().flatten().any(|s| s.abs() > 0.01));
            assert!(distance(&a, &b) < 0.01 * distance(&a, &far));
        }
    }

    #[test]
    fn rendering_is_independent_of_block_size() {
        let patch = Sound { x: 612, y: 708, level: 80, tone: 50, decay: 50, ..Sound::default() };
        let mut chunks = vec![[0.0; 2]; 8192];
        for (i, chunk) in chunks.chunks_mut(127).enumerate() {
            Timbre::new(patch).mix(chunk, (127 * i) as u32, 6000, 60, 110);
        }
        assert_eq!(chunks, render(612, 708));
    }
}
