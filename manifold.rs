// A chart of the instrument manifold. Coordinates and sound controls are shared
// by the native renderer and the browser. No samples or preset switching.
#![cfg_attr(target_arch = "wasm32", no_std)]

use core::f64::consts::TAU;

pub const RATE: u32 = 48_000;
const HZ: f64 = RATE as f64;

// Pad, lead, bell, bass, keys, pluck, kick, snare, hats. Each landmark has
// overlapping influence. The closest label is never used to choose the synth.
const CENTERS: [(u16, u16); 9] = [
    (145, 208), (466, 168), (831, 204),
    (118, 545), (404, 473), (692, 500),
    (242, 820), (528, 809), (855, 790),
];

#[derive(Clone, Copy, Default, Debug, PartialEq)]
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
        self.x <= 1000 && self.y <= 1000 && self.level <= 100
            && (-100..=100).contains(&self.pan) && self.tone <= 100 && self.decay <= 100
    }
}

#[cfg_attr(target_arch = "wasm32", link(wasm_import_module = "env"))]
unsafe extern "C" {
    #[cfg_attr(target_arch = "wasm32", link_name = "wave")]
    fn sin(x: f64) -> f64;
    #[cfg_attr(target_arch = "wasm32", link_name = "power")]
    fn exp2(x: f64) -> f64;
}

fn sine(cycles: f64) -> f64 { unsafe { sin(cycles * TAU) } }
fn power(x: f64) -> f64 { unsafe { exp2(x) } }

fn field(x: f64, y: f64) -> [f64; 9] {
    let w = CENTERS.map(|(u, v)| {
        let dx = x - f64::from(u);
        let dy = y - f64::from(v);
        power(-0.000052 * (dx*dx + dy*dy))
    });
    let sum: f64 = w.iter().sum();
    w.map(|v| v / sum)
}

#[derive(Clone, Copy, Default)]
pub struct Timbre {
    mix: [f64; 9],
    attack: f64,
    length: f64,
    color: f64,
    gain: [f64; 2],
}

impl Timbre {
    pub fn new(s: Sound) -> Self {
        let mix = field(s.x as f64, s.y as f64);
        let pan = s.pan as f64 * 0.00125;
        let gain = 0.46 * s.level as f64 / 100.0;
        let length = power((s.decay as f64 - 50.0) / 32.0);
        Self {
            mix,
            attack: 0.001 + 0.095 * mix[0] + 0.007 * mix[1] + 0.002 * mix[3],
            length,
            color: power((s.tone as f64 - 50.0) / 42.0),
            gain: [gain * sine(0.125 - pan), gain * sine(0.125 + pan)],
        }
    }

    pub fn tail(&self) -> u32 {
        ((0.14 + 0.22 * self.mix[0] + 0.14 * self.mix[2]) * self.length * HZ) as u32
    }

    // The time origin is the start of the note. Absolute phase and indexed
    // noise make any slice reproducible, even across different block sizes.
    pub fn mix(&self, block: &mut [[f64; 2]], age: u32, hold: u32, key: u8, velocity: u8) {
        let [pad, lead, bell, bass, keys, pluck, kick, snare, hats] = self.mix;
        let freq = 440.0 * power((key as f64 - 69.0) / 12.0);
        let drum = 52.0 * power((key as f64 - 36.0) / 48.0);
        let pitch = freq / HZ;
        let tail = self.tail().max(1) as f64;
        let level = velocity as f64 / 127.0;
        let bright = self.color * (0.55 + 0.45 * level);
        let allowed = |ratio: f64| ((0.49 - pitch * ratio) * 22.0).clamp(0.0, 1.0);
        let (h2, h3, h4, h6) = (allowed(2.0), allowed(3.0), allowed(4.19), allowed(6.13));
        let mut prev = noise(age.wrapping_sub(1));
        for (i, lr) in block.iter_mut().enumerate() {
            let sample = age + i as u32;
            let t = sample as f64 / HZ;
            let u = t / self.length;
            let attack = (t / self.attack).min(1.0);
            let release = 1.0 - (sample.saturating_sub(hold) as f64 / tail).min(1.0);
            let env = level * attack * (2.0 - attack) * release * release;

            // A common phase keeps adjacent harmonic spectra coherent.
            let phase = pitch * sample as f64;
            let a = sine(phase);
            let b = sine(2.0 * phase) * h2;
            let c = a * (3.0 - 4.0 * a*a) * h3;
            let shimmer = sine(phase * 1.005) * allowed(1.005);
            let soft = power(-2.7 * u);
            let snap = power(-13.0 * u);
            let mut body = bass * (1.12*a + bright * (0.24*b + 0.10*c))
                + pad * (0.58*a + 0.42*shimmer + bright * 0.20*c)
                + lead * (0.76*a + bright * (0.36*b + 0.32*c))
                + keys * (soft * (0.90*a + 0.17*shimmer) + bright * snap * (0.44*b + 0.16*c))
                + pluck * power(-7.0*u) * (a + bright * (0.48*b + 0.32*c));
            body += bell * power(-1.9*u) * (0.72*a + bright * soft *
                (0.41 * sine(phase * 4.19) * h4 + 0.27 * sine(phase * 6.13) * h6));

            // Integrate a falling kick frequency. The two noise bands share
            // one source so snare-to-hat motion changes texture continuously.
            let n = noise(sample);
            let high = (n - prev) * 0.72;
            prev = n;
            let hit = sine(drum*t + 2.7 * (1.0 - power(-77.0*t)));
            body += kick * (1.44 * hit * power(-8.0*u) + bright * 0.19 * high * power(-310.0*u))
                + snare * (0.65 * sine(drum*t*3.6) + bright * (0.76*n + 0.30*high)) * power(-18.0*u)
                + hats * bright * high * 0.92 * power(-42.0*u);
            let width = (shimmer - a) * (0.21 * pad + 0.10 * keys * soft + 0.07 * lead);
            lr[0] += env * (body + width) * self.gain[0];
            lr[1] += env * (body - width) * self.gain[1];
        }
    }
}

fn noise(mut x: u32) -> f64 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f64 / 2147483648.0 - 1.0
}

#[cfg(target_arch = "wasm32")]
mod web {
    use super::*;

    #[panic_handler]
    fn panic(_: &core::panic::PanicInfo) -> ! { core::arch::wasm32::unreachable() }

    #[unsafe(no_mangle)]
    pub extern "C" fn center(i: usize) -> u32 {
        let (x, y) = CENTERS[i];
        u32::from(x) * 1024 + u32::from(y)
    }

    // Single-threaded WebAssembly instance. JS copies the result before the
    // next call. The only imports are the two pure math functions above.
    static mut WEIGHTS: [f64; 9] = [0.0; 9];
    static mut AUDIO: [[f64; 2]; 2048] = [[0.0; 2]; 2048];

    #[unsafe(no_mangle)]
    pub extern "C" fn weights(x: f64, y: f64) -> *const f64 {
        unsafe { WEIGHTS = field(x, y); }
        (&raw const WEIGHTS).cast()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn synth(x: u16, y: u16, level: u8, pan: i8, tone: u8, decay: u8,
        key: u8, velocity: u8, hold: u32, age: u32, len: usize) -> u32 {
        let timbre = Timbre::new(Sound { track: 0, x, y, level, pan, tone, decay });
        if len == 0 { return timbre.tail(); }
        let audio = unsafe { &mut (&mut *(&raw mut AUDIO))[..len] };
        audio.fill([0.0; 2]);
        timbre.mix(audio, age, hold, key, velocity);
        audio.as_ptr() as u32
    }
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
        let distance = |a: &[[f64; 2]], b: &[[f64; 2]]| a.iter().flatten().zip(b.iter().flatten())
            .map(|(v,w)| (v-w)*(v-w)).sum::<f64>();
        for (i, (x, y)) in CENTERS.iter().copied().enumerate() {
            let a = render(x, y);
            let b = render(x+5, y+5);
            let (u, v) = CENTERS[(i+1)%9];
            let far = render(u, v);
            assert!(a.iter().flatten().any(|s| s.abs() > 0.01));
            assert!(distance(&a,&b) < 0.01 * distance(&a,&far));
        }
    }

    #[test]
    fn rendering_is_independent_of_block_size() {
        let patch = Sound { x: 612, y: 708, level: 80, tone: 50, decay: 50, ..Sound::default() };
        let mut chunks = vec![[0.0; 2]; 8192];
        for (i, chunk) in chunks.chunks_mut(127).enumerate() {
            Timbre::new(patch).mix(chunk, (127*i) as u32, 6000, 60, 110);
        }
        assert_eq!(chunks, render(612, 708));
    }
}
