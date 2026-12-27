//! Wire's original excitation and string bank.
use super::strings::{Amp, ratio, resonance, wave};
use super::{HZ, Sound, noise, power, sine, smooth};

#[derive(Copy, Clone, Default)]
pub(super) struct Shape {
    pub blend: f64,
    pick: f64,
    pickup: f64,
    glass: f64,
    drive: f64,
}
impl Shape {
    pub fn new(s: Sound, weights: &[f64; 9]) -> Self {
        let lead = weights[1];
        let pluck = weights[5];
        // A continuous shoulder leaves drums, bass and keys at their original centers.
        let blend = smooth((lead + pluck - 0.10) / 0.57);
        // An overlap between Pluck and Bell excites the second set of modes.
        let glass = smooth((4. * pluck * weights[2] - 0.045) / 0.78);
        Self {
            blend,
            pick: 0.5 - s.tone as f64 / 240.,
            pickup: 0.12 + 0.18 * s.y as f64 / 1000.,
            glass,
            drive: 0.9 + 3.8 * s.tone as f64 / 100.,
        }
    }
    pub fn amp(self, gain: [f64; 2], lead: f64) -> Option<Amp> {
        let wet = smooth((lead - 0.15) / 0.66);
        (wet > 0.).then_some(Amp { wet, drive: self.drive, gain })
    }
    pub fn strike(
        self,
        peak: f64,
        pitch: f64,
        level: f64,
        hold: u32,
        length: f64,
        pulse: u8,
    ) -> Option<Strike> {
        if self.blend == 0. {
            return None;
        }
        let glass = self.glass;
        let mute = (1. - smooth((hold as f64 / HZ - 0.055) / 0.23)) * (1. - smooth((length - 0.50) / 0.71));
        let stiffness = 0.000065 + 0.00155 * glass;
        let mut count = 0;
        let mut modes = [Mode::default(); MODES];
        let norm = sine(0.5 * self.pick);
        for (i, mode) in modes.iter_mut().enumerate() {
            let n = (i + 1) as f64;
            // Normalize the first partial to the actual requested pitch.
            let ratio = ratio(n, stiffness);
            let high = ratio * peak;
            let taper = smooth((0.475 - high) / 0.065);
            if taper == 0. {
                break;
            }
            let f = ratio * pitch * HZ;
            // A broad body response and a more focused pickup presence peak.
            let body = 0.93 + 0.22 * resonance(f, 198., 83.) + 0.50 * resonance(f, 2330., 860.);
            let contact = 1. / (1. + (n * n - 1.) * (0.0007 + 0.009 * (1. - level)));
            let initial = sine(n * 0.5 * self.pick) / (n * norm);
            let gain = initial * sine(n * 0.5 * self.pickup) * contact * body * taper;
            *mode = Mode { ratio, gain, taper };
            count += 1;
        }
        Some(Strike {
            modes,
            count,
            glass,
            mute,
            level,
            // Integral of a short pitch deflection after a hard pick.
            tension: pitch * HZ * 0.031 * (0.002 + 0.011 * level * level),
            seed: (pulse as u32).wrapping_mul(0x94d049bb) ^ (pitch * HZ * 1234.) as u32,
        })
    }
}

const MODES: usize = 32;
#[derive(Default, Copy, Clone)]
struct Mode {
    ratio: f64,
    gain: f64,
    taper: f64,
}
pub(super) struct Strike {
    modes: [Mode; MODES],
    count: usize,
    glass: f64,
    mute: f64,
    tension: f64,
    level: f64,
    seed: u32,
}
impl Strike {
    pub fn sample(&self, sample: u32, phase: f64, t: f64, u: f64) -> f64 {
        let phase = phase + self.tension * (1. - power(-46.54 * t));
        // A narrow detuned pair on the low modes gives slow beating. In
        // the glass region an upper course blooms after the initial attack.
        let q = power(-(0.067 + 0.090 * self.mute - 0.036 * self.glass) * u);
        let q2 = q * q;
        let (mut loss, mut step) = (q, q * q2);
        let mut dry = 0.;
        let mut air = 0.;
        for (j, m) in self.modes[..self.count].iter().enumerate() {
            let a = m.gain * loss;
            let phi = phase * m.ratio;
            let mode = wave(phi);
            dry += a * mode;
            if j < 5 {
                let pair = wave(phi * (1.00165 + 0.0021 * self.glass));
                dry += a * 0.19 * (pair - mode);
            }
            // The presence of the corresponding high mode guarantees the
            // octave pair lies below its own Nyquist taper.
            if self.glass > 0. && j < 7 && 2 * j + 1 < self.count {
                let high = &self.modes[2 * j + 1];
                air += a * high.taper * wave(phase * high.ratio * 0.9982);
            }
            loss *= step;
            if loss < 1e-14 {
                break;
            }
            step *= q2;
        }
        let bridge = dry * power(-(1.48 + 5.7 * self.mute) * u);
        let bloom = self.glass * (1. - power(-12. * t)) * power(-1.12 * u);
        let mut v = bridge * (1. - 0.52 * bloom) + 0.96 * bloom * air;
        if t < 0.022 {
            // Index the pick scrape by note age. A soft stroke has little pick noise.
            let pos = sample.wrapping_add(self.seed);
            let scrape = noise(pos) - noise(pos.wrapping_sub(3));
            let contact = (1. - t / 0.022).max(0.);
            v += 0.10 * self.level * self.level * scrape * contact * contact;
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::manifold::field;

    fn shape(x: u16, y: u16, tone: u8) -> Shape {
        Shape::new(Sound { x, y, tone, ..Sound::default() }, &field(x as f64, y as f64))
    }

    #[test]
    fn pick_nodes_and_stretch_are_preserved() {
        for (tone, m) in [(0, 2), (40, 3), (60, 4), (72, 5)] {
            let shape = shape(692, 500, tone);
            let s = shape.strike(0.002, 0.002, 0.8, 24000, 1., 0).unwrap();
            assert_eq!(s.count, MODES);
            assert_eq!(s.modes[0].ratio, 1.);
            assert!(s.modes[0].gain > 0.4);
            for (i, mode) in s.modes.iter().enumerate() {
                if (i + 1) % m == 0 {
                    assert!(mode.gain.abs() < 1e-12);
                }
                if i > 0 {
                    assert!(mode.ratio > (i + 1) as f64);
                }
            }
        }
        let glass = shape(756, 371, 60);
        assert!(glass.glass > 0.99);
        let high = glass.strike(0.20, 0.02, 1., 10000, 1., 0).unwrap();
        assert_eq!(high.count, 2);
        assert!(high.modes[..high.count].iter().all(|m| m.ratio * 0.20 < 0.475));
        for (x, y) in [(242, 820), (118, 545), (528, 809), (855, 790), (404, 473)] {
            assert_eq!(shape(x, y, 60).blend, 0.);
        }
    }
}
